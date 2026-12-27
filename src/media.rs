use crate::{
    document::*,
    error,
    files::{absolute, directory, no_link, read_small},
    Change, Result, Store,
};
use base64::Engine;
use image::{ImageReader, Limits};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, Cursor, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub const MAX_ASSET: u64 = 512 * 1024 * 1024;

#[derive(Deserialize, Default, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Import {
    pub path: PathBuf,
    pub title: Option<String>,
    pub description: Option<String>,
    pub source: Option<String>,
    pub project: Option<String>,
    pub occurred_on: Option<String>,
    pub tags: Option<Vec<String>>,
    pub transcript: Option<String>,
    pub transcript_path: Option<PathBuf>,
    #[serde(default)]
    pub ocr: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub mime_type: String,
    pub data: String,
}

fn kind(ext: &str) -> Result<&'static str> {
    Ok(match ext {
        "htm" | "html" => "article",
        "png" | "jpeg" | "jpg" | "gif" | "webp" | "bmp" => "image",
        "mov" | "mp4" | "m4v" | "webm" | "mkv" | "avi" => "video",
        "mp3" | "wav" | "m4a" | "flac" | "ogg" => "audio",
        "txt" | "md" | "srt" | "vtt" | "csv" | "json" | "pdf" | "docx" | "xlsx" | "pptx" => {
            "document"
        }
        _ => return Err("不支持的文件，请导入网页、文本、图片、音视频或文档".into()),
    })
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub(crate) fn check_path(path: &Path, roots: &[PathBuf]) -> Result<()> {
    absolute(path)?;
    no_link(path)?;
    let full = fs::canonicalize(path).map_err(error)?;
    for root in roots {
        absolute(root)?;
        no_link(root)?;
        if full.starts_with(fs::canonicalize(root).map_err(error)?) && root.is_dir() {
            return Ok(());
        }
    }
    Err("仅可读取已授权导入目录内的文件".into())
}

fn article(raw: &str) -> Result<(String, String, Option<String>)> {
    let html = Html::parse_document(raw);
    let first = |selectors: &[&str]| {
        selectors
            .iter()
            .find_map(|s| html.select(&Selector::parse(s).ok()?).next())
    };
    let title = first(&["#activity-name", "h1", "title"])
        .map(|v| {
            v.text()
                .flat_map(str::split_whitespace)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let publisher = first(&["#js_name", "#js_profile_qrcode .profile_nickname"])
        .map(|v| v.text().collect::<String>().trim().to_string())
        .unwrap_or_default();
    let url = first(&["link[rel=canonical]"])
        .and_then(|v| v.attr("href"))
        .or_else(|| first(&["meta[property='og:url']"]).and_then(|v| v.attr("content")))
        .and_then(|s| checked_source(s).ok());
    let root =
        first(&["#js_content", "article", "main", "body"]).ok_or("未找到文章正文，请粘贴正文")?;
    let mut text = String::new();
    for node in root.descendants() {
        let Some(t) = node.value().as_text() else {
            continue;
        };
        if node.ancestors().any(|n| {
            n.value().as_element().is_some_and(|e| {
                matches!(
                    e.name(),
                    "script"
                        | "style"
                        | "template"
                        | "noscript"
                        | "nav"
                        | "footer"
                        | "svg"
                        | "iframe"
                        | "form"
                ) || e.attr("hidden").is_some()
            })
        }) {
            continue;
        }
        let s = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if !s.is_empty() {
            text.push_str(&s);
            text.push('\n');
        }
    }
    if text.is_empty() {
        return Err("网页没有可读正文，请导出完整网页或粘贴正文".into());
    }
    if !publisher.is_empty() {
        text.insert_str(0, &format!("公众号 {publisher}\n\n"));
    }
    Ok((title, text, url))
}

fn image_data(path: &Path) -> Result<image::DynamicImage> {
    let mut reader = ImageReader::open(path)
        .map_err(error)?
        .with_guessed_format()
        .map_err(error)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(160 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|e| format!("图片损坏、过大或格式不支持：{e}"))
}

fn image_label(img: &image::DynamicImage) -> String {
    let (w, h) = (img.width(), img.height());
    let shape = match w.cmp(&h) {
        std::cmp::Ordering::Equal => "方形",
        std::cmp::Ordering::Greater => "横图",
        _ => "竖图",
    };
    let mut counts = [0; 9];
    for p in img.thumbnail(64, 64).to_rgba8().pixels() {
        let [r, g, b, a] = p.0;
        if a < 64 {
            continue;
        }
        let hi = r.max(g).max(b);
        let lo = r.min(g).min(b);
        let idx = if hi < 45 {
            0
        } else if lo > 220 {
            1
        } else if hi - lo < 32 {
            2
        } else if r.abs_diff(g) < 32 && b == lo {
            3
        } else if g.abs_diff(b) < 32 && r == lo {
            4
        } else if r.abs_diff(b) < 32 && g == lo {
            5
        } else if r == hi {
            6
        } else if g == hi {
            7
        } else {
            8
        };
        counts[idx] += 1;
    }
    let color = counts
        .iter()
        .enumerate()
        .filter(|(_, n)| **n > 0)
        .max_by_key(|(_, n)| **n)
        .map(|(i, _)| ["黑", "白", "灰", "黄", "青", "紫", "红", "绿", "蓝"][i])
        .unwrap_or("透明");
    format!("{w} × {h} 像素 · {shape} · 主色近似{color}色")
}

fn seconds(units: u64, scale: Option<u64>) -> Option<f64> {
    let scale = scale.filter(|&v| v != 0)?;
    if units == 0 || units == u64::MAX || units == u64::from(u32::MAX) {
        return None;
    }
    Some(units as f64 / scale as f64)
}

fn video_label(path: &Path) -> Result<String> {
    let mut f = BufReader::new(File::open(path).map_err(error)?);
    let info = mp4parse::read_mp4(&mut f).map_err(|_| "视频容器无法解析，请确认文件完整")?;
    let track = info
        .tracks
        .iter()
        .find(|t| t.track_type == mp4parse::TrackType::Video)
        .ok_or("文件中没有视频轨道")?;
    let mut label = String::from("视频");
    if let Some(header) = &track.tkhd {
        label.push_str(&format!(
            " · {} × {}",
            header.width >> 16,
            header.height >> 16
        ));
    }
    // Presentation duration uses the movie clock. Fragmented recordings can
    // have an incomplete media header with a different time base.
    let movie_scale = info.timescale.as_ref().map(|v| v.0);
    let duration = track
        .tkhd
        .as_ref()
        .and_then(|header| seconds(header.duration, movie_scale))
        .or_else(|| {
            let fragments = info.mvex.as_ref()?;
            seconds(fragments.fragment_duration.as_ref()?.0, movie_scale)
        })
        .or_else(|| {
            if info.mvex.is_some() {
                return None;
            }
            seconds(
                track.duration.as_ref()?.0,
                track.timescale.as_ref().map(|s| s.0),
            )
        });
    if let Some(duration) = duration {
        label.push_str(&format!(" · {duration:.2} 秒"));
    }
    Ok(label)
}

fn copy_hash(src: &Path, mut out: impl Write) -> Result<(u64, String)> {
    no_link(src)?;
    let mut f = File::open(src).map_err(error)?;
    let meta = f.metadata().map_err(error)?;
    if !meta.is_file() || meta.len() > MAX_ASSET || meta.len() == 0 {
        return Err("原件须为非空普通文件，最多 512 MiB".into());
    }
    let mut digest = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    let mut bytes = 0;
    loop {
        let n = f.read(&mut buf).map_err(error)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > MAX_ASSET {
            return Err("超过 512 MiB".into());
        }
        out.write_all(&buf[..n]).map_err(error)?;
        digest.update(&buf[..n]);
    }
    if bytes != meta.len() || f.metadata().map_err(error)?.modified().ok() != meta.modified().ok() {
        return Err("文件导入期间发生变化，请重试".into());
    }
    Ok((bytes, format!("{:x}", digest.finalize())))
}

fn plain(text: &str) -> String {
    text.trim_matches('\u{feff}')
        .trim()
        .replace('<', "＜")
        .replace("](", "]（")
        .replace("]:", "]：")
}

impl Store {
    pub fn import(&self, input: Import, roots: &[PathBuf]) -> Result<Change> {
        check_path(&input.path, roots)?;
        let ext = extension(&input.path);
        let kind = kind(&ext)?;
        if input.ocr && kind != "image" {
            return Err("本机 OCR 仅用于图片".into());
        }
        let mut warning = None;
        let name = input
            .path
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("无效文件名")?
            .to_owned();
        let transcript = if let Some(t) = &input.transcript_path {
            check_path(t, roots)?;
            if !matches!(extension(t).as_str(), "txt" | "srt" | "vtt" | "md") {
                return Err("字幕或转写须为 UTF-8 的 txt、srt、vtt、md".into());
            }
            read_small(t, TEXT_LIMIT)?
        } else {
            String::new()
        };
        self.available()?;
        let folder = self.assets()?;
        directory(&folder)?;
        let mut temp = NamedTempFile::new_in(&folder).map_err(error)?;
        let (bytes, sha256) = copy_hash(&input.path, &mut temp)?;
        temp.as_file().sync_all().map_err(error)?;
        let asset = Asset {
            sha256,
            bytes,
            ext: ext.clone(),
            filename: name.clone(),
        };
        let mut title = input.title.unwrap_or_default();
        let mut source = input.source.filter(|s| !s.trim().is_empty());
        let mut parts = vec![plain(&input.description.unwrap_or_default())];
        match kind {
            "article" => {
                let (headline, text, url) = article(&read_small(temp.path(), TEXT_LIMIT)?)?;
                if title.trim().is_empty() {
                    title = headline;
                }
                if source.is_none() {
                    source = url;
                }
                parts.push(plain(&text));
            }
            "image" => {
                let image = image_data(temp.path())?;
                parts.push(image_label(&image));
                if input.ocr {
                    match crate::ocr::recognize(&image) {
                        Ok(text) => {
                            parts.push(format!("## 本机 OCR 文本（待校对）\n\n{}", plain(&text)))
                        }
                        Err(e) => warning = Some(format!("{e}，已保存原件，可手动补充文字。")),
                    }
                }
            }
            "video" if matches!(ext.as_str(), "mp4" | "m4v" | "mov") => {
                parts.push(video_label(temp.path())?)
            }
            "document" if !matches!(ext.as_str(), "docx" | "xlsx" | "pptx" | "pdf") => {
                parts.push(plain(&read_small(temp.path(), TEXT_LIMIT)?))
            }
            _ => {}
        }
        for text in [transcript, input.transcript.unwrap_or_default()] {
            if !text.trim().is_empty() {
                parts.push(format!("## 识别文本或字幕\n\n{}", plain(&text)));
            }
        }
        if title.trim().is_empty() {
            title = input
                .path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
        }
        parts.push(format!("文件名 {} · {bytes} 字节", plain(&name)));
        let content = parts
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let save = Save {
            title,
            content,
            source,
            kind: Some(kind.into()),
            tags: input.tags,
            project: input.project,
            occurred_on: input.occurred_on,
            ..Default::default()
        };
        let validated = build(
            "import".to_string(),
            save.clone(),
            None,
            Some(asset.clone()),
        )?;
        serialize(&validated, self.profile.is_some())?;
        let _lock = self.lock()?;
        let target = folder.join(asset.key()?);
        no_link(&target)?;
        if target.try_exists().map_err(error)? {
            if copy_hash(&target, std::io::sink())?.1 != asset.sha256 {
                return Err("已有原件校验失败，拒绝覆盖".into());
            }
        } else {
            temp.persist_noclobber(&target).map_err(error)?;
        }
        let mut saved = self.save_locked(save, Some(asset))?;
        if let Some(message) = warning {
            saved.warnings.push(message);
        }
        Ok(saved)
    }

    pub fn preview(&self, slug: &str) -> Result<Preview> {
        let entry = self.read(slug)?;
        if entry.meta.kind != "image" {
            return Err("只有图片支持视觉预览".into());
        }
        let p = entry.asset_path.ok_or("原件不存在")?;
        let asset = entry.meta.asset.ok_or("不是图片附件")?;
        if copy_hash(&p, std::io::sink())?.1 != asset.sha256 {
            return Err("图片校验失败".into());
        }
        let img = image_data(&p)?;
        let img = if img.width() > 1280 || img.height() > 1280 {
            img.thumbnail(1280, 1280)
        } else {
            img
        };
        let mut data = Cursor::new(Vec::new());
        img.to_rgb8()
            .write_to(&mut data, image::ImageFormat::Jpeg)
            .map_err(error)?;
        Ok(Preview {
            mime_type: "image/jpeg".into(),
            data: base64::engine::general_purpose::STANDARD.encode(data.into_inner()),
        })
    }
}
