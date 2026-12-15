import { ref } from 'vue'

export const fieldMessage = ref('')
type Control = HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement
const isControl = (target: unknown): target is Control =>
  target instanceof HTMLInputElement ||
  target instanceof HTMLTextAreaElement ||
  target instanceof HTMLSelectElement

export function installValidation(root: HTMLElement) {
  const edited = new WeakSet<Control>()
  let current: Control | null = null,
    firstInBatch: Control | null = null
  function link(control: Control, show: boolean) {
    const ids = (control.getAttribute('aria-describedby') || '')
      .split(/\s+/)
      .filter((id) => id && id !== 'field-validation-feedback')
    if (show) ids.push('field-validation-feedback')
    if (ids.length) control.setAttribute('aria-describedby', ids.join(' '))
    else control.removeAttribute('aria-describedby')
  }
  function clear(control: Control) {
    control.setAttribute('aria-invalid', 'false')
    link(control, false)
    if (current === control) {
      current = null
      fieldMessage.value = ''
    }
  }
  function show(control: Control) {
    if (current && current !== control) link(current, false)
    current = control
    control.setAttribute('aria-invalid', 'true')
    link(control, true)
    const label =
      control.labels?.[0]?.textContent
        ?.replace(/[＊*]/g, '')
        .replace(/\s+/g, ' ')
        .trim() || '此项'
    const v = control.validity
    const message = v.valueMissing
      ? '请填写此项。'
      : v.rangeUnderflow
        ? `不得小于 ${control.getAttribute('min')}。`
        : v.rangeOverflow
          ? `不得大于 ${control.getAttribute('max')}。`
          : v.patternMismatch
            ? '请按照字段提示的格式填写。'
            : v.typeMismatch
              ? '请输入有效的地址。'
              : control.validationMessage
    fieldMessage.value = `${label}：${message}`
  }
  function initialise(node: Element) {
    if (isControl(node) && !node.hasAttribute('aria-invalid'))
      node.setAttribute('aria-invalid', 'false')
    node.querySelectorAll('input,textarea,select').forEach((el) => {
      if (!el.hasAttribute('aria-invalid'))
        el.setAttribute('aria-invalid', 'false')
    })
  }
  initialise(root)
  new MutationObserver((records) => {
    if (current && !root.contains(current)) clear(current)
    records.forEach((record) =>
      record.addedNodes.forEach((node) => {
        if (node instanceof Element) initialise(node)
      }),
    )
  }).observe(root, { childList: true, subtree: true })
  root.addEventListener('input', (event) => {
    if (isControl(event.target)) {
      edited.add(event.target)
      if (event.target.validity.valid) clear(event.target)
    }
  })
  root.addEventListener(
    'blur',
    (event) => {
      if (isControl(event.target) && edited.has(event.target)) {
        if (event.target.validity.valid) clear(event.target)
        else show(event.target)
      }
    },
    true,
  )
  root.addEventListener(
    'focus',
    (event) => {
      if (
        isControl(event.target) &&
        event.target.getAttribute('aria-invalid') === 'true'
      )
        show(event.target)
    },
    true,
  )
  root.addEventListener(
    'invalid',
    (event) => {
      if (!isControl(event.target)) return
      const control = event.target
      edited.add(control)
      control.setAttribute('aria-invalid', 'true')
      if (!firstInBatch) {
        firstInBatch = control
        show(control)
        queueMicrotask(() => {
          firstInBatch = null
        })
      }
    },
    true,
  )
  root.addEventListener(
    'reset',
    (event) => {
      if (event.target instanceof HTMLFormElement)
        for (const el of event.target.elements)
          if (isControl(el)) {
            edited.delete(el)
            clear(el)
          }
    },
    true,
  )
}
