use crate::{document::short, history::redact, Result};
use image::DynamicImage;

fn east_asian(c: char) -> bool {
    matches!(c,'\u{3400}'..='\u{9fff}'|'\u{f900}'..='\u{faff}'|'\u{20000}'..='\u{323af}'|'\u{3040}'..='\u{30ff}')
}

fn tidy(line: &str) -> String {
    let mut output = String::new();
    let mut gap = false;
    let mut before = false;
    for c in line.chars() {
        if c.is_whitespace() {
            gap = !output.is_empty();
        } else {
            if gap && (!before || !east_asian(c)) {
                output.push(' ');
            }
            output.push(c);
            before = east_asian(c);
            gap = false;
        }
    }
    output
}

pub(crate) fn recognize(img: &DynamicImage) -> Result<String> {
    let max = 3600;
    let smaller;
    let source = if img.width() > max || img.height() > max {
        smaller = img.thumbnail(max, max);
        &smaller
    } else {
        img
    };
    let raw = native(source)?;
    let body = raw
        .lines()
        .map(tidy)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if body.trim().is_empty() {
        return Err("未识别到图片文字".into());
    }
    Ok(short(&redact(&body), 64000))
}

#[cfg(windows)]
fn native(img: &DynamicImage) -> Result<String> {
    use windows::{
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
    };
    let extract = || -> windows::core::Result<String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let limit = OcrEngine::MaxImageDimension()?;
        let image = if img.width() > limit || img.height() > limit {
            img.thumbnail(limit, limit).to_luma8()
        } else {
            img.to_luma8()
        };
        let out = DataWriter::new()?;
        out.WriteBytes(image.as_raw())?;
        let buffer = out.DetachBuffer()?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Gray8,
            image.width() as i32,
            image.height() as i32,
        )?;
        let recognized = engine.RecognizeAsync(&bitmap)?.get()?;
        let lines = recognized.Lines()?;
        let mut text = String::new();
        for idx in 0..lines.Size()? {
            text.push_str(&lines.GetAt(idx)?.Text()?.to_string_lossy());
            text.push('\n');
        }
        Ok(text)
    };
    extract().map_err(|e| format!("系统文字识别不可用，请检查本机 OCR 语言包（{e}）"))
}

#[cfg(target_os = "macos")]
fn native(img: &DynamicImage) -> Result<String> {
    use crate::error;
    use std::process::Command;
    let mut file = tempfile::Builder::new()
        .suffix(".png")
        .tempfile()
        .map_err(error)?;
    img.write_to(&mut file, image::ImageFormat::Png)
        .map_err(error)?;
    let script = r#"
ObjC.import('Foundation')
ObjC.import('Vision')
function run(args) {
    const url=$.NSURL.fileURLWithPath(args[0])
    const request=$.VNRecognizeTextRequest.alloc.init
    request.recognitionLevel=0
    request.recognitionLanguages=['zh-Hans','en-US']
    const reader=$.VNImageRequestHandler.alloc.initWithURLOptions(url,$.NSDictionary.dictionary)
    const error=Ref()
    if (!reader.performRequestsError([request],error)) throw Error('OCR unavailable')
    const lines=[]
    const results=request.results
    for(let i=0;i<results.count;i++) {
        const options=results.objectAtIndex(i).topCandidates(1)
        if (options.count>0) lines.push(ObjC.unwrap(options.firstObject.string))
    }
    return lines.join('\n')
}
"#;
    let output = Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", script])
        .arg(file.path())
        .output()
        .map_err(error)?;
    if !output.status.success() {
        return Err("系统文字识别不可用".into());
    }
    String::from_utf8(output.stdout).map_err(error)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn native(_img: &DynamicImage) -> Result<String> {
    Err("当前系统没有配置本机 OCR".into())
}

#[cfg(test)]
mod tests {
    use super::tidy;
    #[test]
    fn join_only_character_gaps() {
        assert_eq!(
            tidy("  报 价 审 批   API Status 200 "),
            "报价审批 API Status 200"
        );
        assert_eq!(tidy("维 护 6 月 计 划"), "维护 6 月计划");
    }
}
