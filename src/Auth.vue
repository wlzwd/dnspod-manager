<script setup lang="ts">
import { ref } from 'vue'
import { Eye, EyeOff, KeyRound, ShieldCheck, UserRound, LoaderCircle } from 'lucide-vue-next'
import Logo from './Logo.vue'
defineProps<{ busy: boolean; settings?: boolean; error: string }>()
const emit = defineEmits<{ login: [id: string, token: string, remember: boolean] }>()
const id = ref(''),
  token = ref(''),
  remember = ref(true),
  show = ref(false)
function submit() {
  emit('login', id.value, token.value, remember.value)
  show.value = false
}
</script>
<template>
  <form class="auth" @submit.prevent="submit">
    <div v-if="!settings" class="login-brand">
      <Logo />
      <h1>DNSPod 管理器</h1>
    </div>
    <label
      >API ID
      <span class="box"
        ><UserRound /><input
          v-model.trim="id"
          autocomplete="off"
          placeholder="请输入 API ID"
          inputmode="numeric"
          pattern="[0-9]+"
          required
          maxlength="30"
      /></span>
    </label>
    <label
      >API Token
      <span class="box"
        ><KeyRound /><input
          v-model="token"
          :type="show ? 'text' : 'password'"
          autocomplete="off"
          autocapitalize="none"
          spellcheck="false"
          placeholder="请输入 DNSPod Token"
          required
          maxlength="1024" />
        <button
          type="button"
          class="icon"
          :aria-label="show ? '隐藏 Token' : '显示 Token'"
          @click="show = !show"
        >
          <EyeOff v-if="!show" /><Eye v-else /></button
      ></span>
    </label>
    <label class="check"><input type="checkbox" v-model="remember" />记住凭据并自动连接</label>
    <p class="error" role="alert" v-if="error">{{ error }}</p>
    <button class="primary connect" :disabled="busy">
      <LoaderCircle class="spin" v-if="busy" />{{
        busy ? '正在连接…' : settings ? '切换连接' : '连接 DNSPod'
      }}
    </button>
    <div class="hint"><ShieldCheck />凭据仅保存在本机</div>
  </form>
</template>
