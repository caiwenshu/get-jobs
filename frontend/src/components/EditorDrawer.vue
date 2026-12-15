<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, useId } from 'vue'
import { CloseOutlined, SaveOutlined } from '@ant-design/icons-vue'

const props = defineProps<{
  title: string
  formId: string
  submitLabel: string
  busy: boolean
  dirty: boolean
  error: string
  notice: string
  fieldMessage: string
}>()
const emit = defineEmits<{ close: [] }>()
const dialog = ref<HTMLDialogElement>()
const discard = ref(false)
const headingId = useId()
const discardId = useId()
const keepButton = ref<HTMLButtonElement>()

async function requestClose(event?: Event) {
  event?.preventDefault()
  if (props.busy) return
  if (props.dirty) {
    discard.value = true
    await nextTick()
    keepButton.value?.focus()
  } else dialog.value?.close()
}
onMounted(() => dialog.value?.showModal())
onBeforeUnmount(() => dialog.value?.close())
</script>

<template>
  <dialog
    ref="dialog"
    class="editor-drawer"
    :aria-labelledby="headingId"
    @cancel="requestClose"
    @close="emit('close')"
  >
    <div class="editor-shell">
      <header class="editor-heading">
        <div>
          <span class="eyebrow">编辑设置</span>
          <h1 :id="headingId">{{ title }}</h1>
        </div>
        <button
          type="button"
          class="icon-button"
          aria-label="关闭编辑"
          :disabled="busy"
          @click="requestClose"
        >
          <CloseOutlined aria-hidden="true" />
        </button>
      </header>
      <div class="editor-body">
        <div
          v-if="error"
          id="editor-error"
          class="feedback error-feedback"
          role="alert"
          tabindex="-1"
        >
          {{ error }}
        </div>
        <div
          v-else-if="fieldMessage"
          id="field-validation-feedback"
          class="feedback error-feedback"
          role="status"
        >
          {{ fieldMessage }}
        </div>
        <div v-else-if="notice" class="feedback success-feedback" role="status">
          {{ notice }}
        </div>
        <fieldset class="editor-fields" :disabled="busy"><slot /></fieldset>
      </div>
      <footer class="editor-footer">
        <div
          class="editor-discard"
          :style="{ visibility: discard ? 'visible' : 'hidden' }"
        >
          <p :id="discardId">有尚未保存的修改，放弃后不会保存本次内容。</p>
          <div>
            <button
              type="button"
              class="text-button danger-text"
              :disabled="busy || !discard"
              :aria-describedby="discardId"
              @click="dialog?.close()"
            >
              放弃修改
            </button>
            <button
              ref="keepButton"
              type="button"
              class="text-button"
              :disabled="busy || !discard"
              :aria-describedby="discardId"
              @click="discard = false"
            >
              继续编辑
            </button>
          </div>
        </div>
        <div class="editor-actions">
          <button
            type="button"
            class="button secondary"
            :disabled="busy"
            @click="requestClose"
          >
            取消
          </button>
          <button
            type="submit"
            :form="formId"
            class="button primary"
            :disabled="busy"
          >
            <SaveOutlined aria-hidden="true" />{{
              busy ? '处理中…' : submitLabel
            }}
          </button>
        </div>
      </footer>
    </div>
  </dialog>
</template>
