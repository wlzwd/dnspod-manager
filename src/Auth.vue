<script setup lang="ts">
import { computed, ref } from 'vue'
import { Eye, EyeOff, KeyRound, ShieldCheck, UserRound, LoaderCircle } from 'lucide-vue-next'
import Logo from './Logo.vue'
import { providerNames, type Provider } from './model'
const props = defineProps<{
  busy: boolean
  provider: Provider
  saved: boolean
  settings?: boolean
  error: string
}>()
const emit = defineEmits<{
  login: [id: string, token: string, remember: boolean]
  choose: [provider: Provider]
  restore: []
}>()
const fields = computed(
  () =>
    ({
      dnspod: {
        id: 'API ID',
        secret: 'API Token',
        placeholder: '请输入 DNSPod Token',
        hint: '凭据仅加密保存在本机',
      },
      aliyun: {
        id: 'AccessKey ID',
        secret: 'AccessKey Secret',
        placeholder: '请输入 AccessKey Secret',
        hint: '建议使用仅授予云解析权限的 RAM 用户',
      },
      porkbun: {
        id: 'API Key',
        secret: 'Secret API Key',
        placeholder: '请输入 Secret API Key',
        hint: '请先在 Porkbun 为域名开启 API Access',
      },
    })[props.provider],
)
const manual = ref(false)
const reuse = computed(() => props.saved && !manual.value)
const id = ref(''),
  token = ref(''),
  remember = ref(true),
  show = ref(false)
function toggleManual() {
  manual.value = !manual.value
  show.value = false
  id.value = ''
  token.value = ''
}
function submit() {
  if (props.busy) return
  if (reuse.value) return emit('restore')
  emit('login', id.value, token.value, remember.value)
  show.value = false
}
</script>
<template>
  <form class="auth" @submit.prevent="submit">
    <div v-if="!settings" class="login-brand">
      <Logo />
      <h1>DNSHub</h1>
    </div>
    <div class="schemes provider-tabs" role="group" aria-label="DNS 服务商">
      <button
        v-for="(name, key) in providerNames"
        :key="key"
        type="button"
        :class="{ chosen: provider === key }"
        :disabled="busy"
        :aria-pressed="provider === key"
        @click="provider !== key && emit('choose', key)"
      >
        {{ name }}
      </button>
    </div>
    <div class="saved-key" v-if="reuse">
      <ShieldCheck />本机已保存 {{ providerNames[provider] }} 凭据
    </div>
    <template v-else>
      <label>
        {{ fields.id }}
        <span class="box"
          ><UserRound /><input
            v-model.trim="id"
            autocomplete="off"
            :placeholder="'请输入 ' + fields.id"
            :inputmode="provider === 'dnspod' ? 'numeric' : 'text'"
            :pattern="
              provider === 'dnspod' ? '[0-9]+' : provider === 'aliyun' ? '[a-zA-Z0-9]+' : undefined
            "
            autocapitalize="none"
            spellcheck="false"
            :disabled="busy"
            required
            :maxlength="provider === 'dnspod' ? 30 : 128"
        /></span>
      </label>
      <label
        >{{ fields.secret }}
        <span class="box"
          ><KeyRound /><input
            v-model="token"
            :type="show ? 'text' : 'password'"
            autocomplete="off"
            autocapitalize="none"
            spellcheck="false"
            :placeholder="fields.placeholder"
            :disabled="busy"
            required
            maxlength="1024" />
          <button
            type="button"
            class="icon"
            :aria-label="show ? '隐藏密钥' : '显示密钥'"
            @click="show = !show"
          >
            <EyeOff v-if="!show" /><Eye v-else /></button
        ></span>
      </label>
      <label class="check"
        ><input type="checkbox" v-model="remember" :disabled="busy" />记住凭据并自动连接</label
      >
    </template>
    <p class="error" role="alert" v-if="error">{{ error }}</p>
    <button class="primary connect" :disabled="busy">
      <LoaderCircle class="spin" v-if="busy" />{{
        busy ? '正在连接…' : reuse ? '使用已保存的凭据连接' : '连接 ' + providerNames[provider]
      }}
    </button>
    <button class="manual-key" type="button" v-if="saved" @click="toggleManual" :disabled="busy">
      {{ reuse ? '使用其他凭据' : '返回已保存的凭据' }}
    </button>
    <div class="hint" v-if="!reuse"><ShieldCheck />{{ fields.hint }}</div>
  </form>
</template>
