const tabList = document.querySelector('.tabs')
const tabs = Array.from(tabList.querySelectorAll('button'))
const records = tabs.map(tab => document.getElementById(tab.getAttribute('aria-controls')))

function showRecord(index) {
  tabs.forEach((tab, i) => {
    const selected = i === index
    tab.setAttribute('aria-selected', String(selected))
    tab.tabIndex = selected ? 0 : -1
    records[i].hidden = !selected
  })
}

function followRecordLink() {
  const i = records.findIndex(record => '#' + record.id === location.hash)
  if (i === -1) return
  showRecord(i)
  records[i].querySelector('details').open = true
}

records.forEach((record, i) => {
  record.setAttribute('role', 'tabpanel')
  record.setAttribute('aria-labelledby', tabs[i].id)
})

tabs.forEach((tab, index) => tab.addEventListener('click', () => showRecord(index)))
tabList.addEventListener('keydown', event => {
  const index = tabs.indexOf(event.target)
  if (index === -1) return
  let next
  switch (event.key) {
    case 'ArrowRight':
    case 'ArrowDown':
      next = (index + 1) % tabs.length
      break
    case 'ArrowLeft':
    case 'ArrowUp':
      next = (index - 1 + tabs.length) % tabs.length
      break
    case 'Home':
      next = 0
      break
    case 'End':
      next = tabs.length - 1
      break
    default:
      return
  }
  event.preventDefault()
  showRecord(next)
  tabs[next].focus()
})
document.querySelector('.recovered-link').addEventListener('click', () => {
  showRecord(0)
  records[0].querySelector('details').open = true
})
window.addEventListener('hashchange', followRecordLink)
showRecord(0)
followRecordLink()
tabList.hidden = false

for (const item of document.querySelectorAll('.command')) {
  const command = item.querySelector('code')
  const label = item.querySelector('span').textContent
  const button = document.createElement('button')
  const status = document.getElementById('copy-status')
  button.type = 'button'
  button.className = 'copy-button'
  button.textContent = '复制'
  button.setAttribute('aria-label', '复制' + label + '命令')
  let resetTimer
  button.addEventListener('click', async () => {
    clearTimeout(resetTimer)
    let feedback
    try {
      await navigator.clipboard.writeText(command.textContent)
      button.textContent = '已复制'
      feedback = label + '命令已复制'
    } catch {
      const selection = window.getSelection()
      const range = document.createRange()
      range.selectNodeContents(command)
      selection.removeAllRanges()
      selection.addRange(range)
      button.textContent = '已选中'
      feedback = '已选中' + label + '命令，请手动复制'
    }
    status.textContent = feedback
    resetTimer = setTimeout(() => {
      button.textContent = '复制'
      if (status.textContent === feedback) status.textContent = ''
    }, 2300)
  })
  item.append(button)
}
