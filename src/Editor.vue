<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { X, Copy, Check, Trash2, ChevronDown, LockKeyhole, LoaderCircle } from 'lucide-vue-next'
import { initial, recordTypes, hasPriority, type Provider, type Row, type Change } from './model'
const props = defineProps<{
  provider: Provider
  row?: Row
  domain: string
  lines: string[]
  note: boolean
  busy: boolean
  error: string
}>()
const emit = defineEmits<{ close: []; save: [item: Change]; remove: [row: Row] }>()
const r = props.row
const locked = r?.protected
const pork = props.provider === 'porkbun'
const f = reactive(initial(r, props.provider))
const priority = computed(() => hasPriority(props.provider, f.kind))
const copy = ref(false),
  invalid = ref('')
const available = computed(() => Array.from(new Set([...recordTypes(props.provider), r?.kind || 'A'])))
const lines = computed(() => Array.from(new Set(['默认', ...props.lines, f.line])))
const changed = computed(() => JSON.stringify(f) !== JSON.stringify(initial(r, props.provider)))
const title = locked ? '记录详情' : props.note ? '编辑备注' : r ? '编辑记录' : '添加记录'
async function copyID() {
  try {
    await navigator.clipboard.writeText(r!.id)
    copy.value = true
    setTimeout(() => (copy.value = false), 1600)
  } catch {
    invalid.value = '请选中记录 ID 后手动复制'
  }
}
function submit() {
  invalid.value = ''
  if (locked || props.busy) return
  const form = {
    ...f,
    name: f.name.trim(),
    value: f.value.trim(),
    remark: f.remark.trim(),
    line: f.line.trim(),
  }
  if (r && props.note) {
    emit('save', { action: 'remark', id: r.id, remark: form.remark })
    return
  }
  if (!form.name || !form.value || !form.line || !Number.isInteger(form.ttl) || form.ttl < 1) {
    invalid.value = '请填写完整记录，TTL 需为正整数'
    return
  }
  if (!priority.value) form.mx = pork ? 0 : 10
  emit('save', r ? { action: 'edit', id: r.id, form } : { action: 'create', form })
}
</script>
<template>
  <form class="editor" @submit.prevent="submit" :aria-label="title">
    <header>
      <div>
        <h2>{{ title }}</h2>
        <div v-if="r" class="rid">
          记录 ID <span>{{ r.id }}</span>
          <button type="button" class="icon" aria-label="复制记录 ID" @click="copyID">
            <Check v-if="copy" /><Copy v-else />
          </button>
        </div>
      </div>
      <button type="button" aria-label="关闭" class="icon" @click="emit('close')" :disabled="busy">
        <X />
      </button>
    </header>
    <div class="fields">
      <div class="hint protect" v-if="locked"><LockKeyhole />此记录已锁定或受系统保护，仅供查看</div>
      <div v-if="note" class="summary">
        <strong>{{ r?.name }} · {{ r?.kind }}</strong>
        <p>{{ r?.value }}</p>
      </div>
      <template v-else>
        <label
          >主机记录<span class="box"
            ><input
              v-model="f.name"
              required
              :readonly="locked"
              autocapitalize="none"
              spellcheck="false"
              placeholder="@"
            /><span class="suffix" :title="domain">.{{ domain }}</span></span
          ></label
        >
        <div :class="{ pair: !pork || priority }">
          <label
            >记录类型<span class="box"
              ><select v-model="f.kind" :disabled="locked">
                <option v-for="t in available" :key="t">{{ t }}</option></select
              ><ChevronDown /></span
          ></label>
          <label v-if="!pork"
            >线路<span class="box"
              ><select v-model="f.line" :disabled="locked">
                <option v-for="line in lines" :key="line">{{ line }}</option></select
              ><ChevronDown /></span
          ></label>
          <label v-else-if="priority"
            >{{ f.kind }} 优先级<input
              v-model.number="f.mx"
              type="number"
              min="0"
              max="65535"
              inputmode="numeric"
              :readonly="locked"
              required
          /></label>
        </div>
        <label
          >记录值<textarea
            :placeholder="pork && f.kind === 'SRV' ? '权重 端口 目标主机' : undefined"
            v-if="
              [
                'TXT',
                'CAA',
                'SRV',
                'HTTPS',
                'SVCB',
                'TLSA',
                'SMIMEA',
                'OPENPGPKEY',
                'DS',
                'SSHFP',
              ].includes(f.kind)
            "
            rows="3"
            v-model="f.value"
            required
            :readonly="locked"
            autocapitalize="none"
            spellcheck="false"
          ></textarea>
          <input
            v-else
            v-model="f.value"
            type="text"
            required
            :readonly="locked"
            placeholder="请输入记录值"
            autocapitalize="none"
            spellcheck="false"
        /></label>
        <label v-if="!pork && f.kind === 'MX'"
          >MX 优先级<input
            type="number"
            v-model.number="f.mx"
            inputmode="numeric"
            min="1"
            :max="provider === 'aliyun' ? 50 : 20"
            :readonly="locked"
            required
        /></label>
        <label
          >TTL<span class="box"
            ><input
              type="number"
              v-model.number="f.ttl"
              inputmode="numeric"
              required
              min="1"
              max="2147483647"
              :readonly="locked"
            /><span>秒</span></span
          ></label
        >
      </template>
      <label
        >备注<textarea
          v-model="f.remark"
          :rows="note ? 5 : 2"
          placeholder="可选"
          :readonly="locked"
        ></textarea>
      </label>
    </div>
    <p class="error" role="alert" v-if="invalid || error">{{ invalid || error }}</p>
    <footer>
      <button
        v-if="r && !locked && !note"
        type="button"
        class="danger ghost"
        @click="emit('remove', r)"
        :disabled="busy"
      >
        <Trash2 />删除
      </button>
      <span class="spacer"></span
      ><button type="button" class="outline" @click="emit('close')" :disabled="busy">
        {{ locked ? '关闭' : '取消' }}
      </button>
      <button v-if="!locked" class="primary" :disabled="busy || !!(r && !changed)">
        <LoaderCircle v-if="busy" class="spin" />{{ r ? '保存更改' : '添加记录' }}
      </button>
    </footer>
  </form>
</template>
