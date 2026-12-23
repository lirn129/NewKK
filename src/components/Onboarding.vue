<script setup lang="ts">
import { ref } from 'vue'
import { BookOpen, Check, Compass, Heart, Play, ShieldCheck, Sparkles } from 'lucide-vue-next'
import { useAppStore } from '../store'

const store = useAppStore()
const agreed = ref(false)
const saving = ref(false)

async function enter() {
  if (!agreed.value || saving.value) return
  saving.value = true
  try {
    await store.updateSettings({ adultConfirmed: true, onboardingDone: true })
    store.toast('欢迎来到 NewKK', 'success')
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <div class="onboarding">
    <div class="orb orb-a" />
    <div class="orb orb-b" />
    <div class="orb orb-c" />

    <div class="onboard-visual">
      <div class="brand-lockup">
        <img src="/icon.png" alt="NewKK" />
        <div>
          <h1>New<span>KK</span></h1>
          <p>发现 · 阅读 · 收藏，一站完成</p>
        </div>
      </div>

      <div class="collage">
        <div class="float-card fc-1">
          <div class="fc-icon" style="background: linear-gradient(135deg, #ff6b5e, #ff9f6b)"><Compass /></div>
          <div><b>发现</b><span>跨站推荐与分类浏览</span></div>
        </div>
        <div class="float-card fc-2">
          <div class="fc-icon" style="background: linear-gradient(135deg, #8b7bff, #c38bff)"><BookOpen /></div>
          <div><b>沉浸阅读</b><span>条漫、翻页与双页模式</span></div>
        </div>
        <div class="float-card fc-3">
          <div class="fc-icon" style="background: linear-gradient(135deg, #4aa8ff, #7fd0ff)"><Play /></div>
          <div><b>高清播放</b><span>HLS 线路、选集与续播</span></div>
        </div>
        <div class="float-card fc-4">
          <div class="fc-icon" style="background: linear-gradient(135deg, #ff5fa2, #ff8bc4)"><Heart /></div>
          <div><b>收藏与追更</b><span>收藏夹、历史与离线缓存</span></div>
        </div>
        <div class="hero-ring">
          <div class="hero-ring-inner">
            <Sparkles />
          </div>
        </div>
      </div>

      <div class="visual-foot">
        <span class="dot-live" /> 内置 100+ 站点插件 · 本地数据 · 原生性能
      </div>
    </div>

    <div class="onboard-panel">
      <div class="panel-card">
        <div class="adult-chip">18+ 仅限成年人</div>
        <h2>进入之前，请确认</h2>
        <p class="panel-desc">
          NewKK 是一个面向成年人的内容聚合客户端。所有内容均来自第三方站点，本应用不托管任何原站内容。
        </p>

        <ul class="rules">
          <li>
            <span class="rule-icon"><ShieldCheck /></span>
            <div>
              <b>仅限成年人在当地法律允许的范围内使用</b>
              <p>请确认你已年满 18 周岁，且访问此类内容在你的所在地区合法。</p>
            </div>
          </li>
          <li>
            <span class="rule-icon"><BookOpen /></span>
            <div>
              <b>由你自行判断与承担使用风险</b>
              <p>请遵守所在地区的法律法规，尊重内容版权；站点可用性由原站决定。</p>
            </div>
          </li>
          <li>
            <span class="rule-icon"><Heart /></span>
            <div>
              <b>你的数据只保存在本机</b>
              <p>收藏、进度、设置与登录状态均存储在本地，不会上传到我们的服务器。</p>
            </div>
          </li>
        </ul>

        <label class="agree" :class="{ checked: agreed }">
          <input v-model="agreed" type="checkbox" />
          <span class="agree-box"><Check v-if="agreed" /></span>
          <span>我已年满 18 周岁，并确认访问此类内容在我的所在地区合法</span>
        </label>

        <button class="btn btn-primary btn-lg enter-btn" :disabled="!agreed || saving" @click="enter">
          <span v-if="saving" class="spinner" style="width: 18px; height: 18px; border-color: rgba(255,255,255,.4); border-top-color: #fff" />
          {{ saving ? '正在准备…' : '进入 NewKK' }}
        </button>
        <p class="panel-foot">继续即表示你已阅读并同意上述说明</p>
      </div>
    </div>
  </div>
</template>

<style scoped>
.onboarding {
  position: fixed;
  inset: 0;
  z-index: 500;
  display: grid;
  grid-template-columns: 1.08fr 0.92fr;
  background: #080910;
  color: #f2f4fb;
  overflow: hidden;
}
.orb {
  position: absolute;
  border-radius: 50%;
  filter: blur(90px);
  opacity: 0.55;
  animation: float-orb 14s ease-in-out infinite;
  pointer-events: none;
}
.orb-a {
  width: 520px;
  height: 520px;
  left: -140px;
  top: -160px;
  background: #6d4bff;
}
.orb-b {
  width: 460px;
  height: 460px;
  right: 24%;
  bottom: -180px;
  background: #ff6b5e;
  opacity: 0.38;
  animation-delay: -5s;
}
.orb-c {
  width: 340px;
  height: 340px;
  right: -100px;
  top: 8%;
  background: #38bdf8;
  opacity: 0.3;
  animation-delay: -9s;
}

.onboard-visual {
  position: relative;
  padding: 56px 60px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  z-index: 2;
}
.brand-lockup {
  display: flex;
  align-items: center;
  gap: 16px;
}
.brand-lockup img {
  width: 58px;
  height: 58px;
  border-radius: 18px;
  box-shadow: 0 16px 34px -14px rgba(255, 107, 94, 0.65), 0 0 0 1px rgba(255, 255, 255, 0.12);
}
.brand-lockup h1 {
  font-size: 32px;
  font-weight: 800;
  letter-spacing: -0.04em;
  line-height: 1.05;
}
.brand-lockup h1 span {
  background: linear-gradient(135deg, #ff6b5e, #ffa36b);
  -webkit-background-clip: text;
  background-clip: text;
  color: transparent;
}
.brand-lockup p {
  margin-top: 6px;
  font-size: 13.5px;
  color: rgba(242, 244, 251, 0.62);
  letter-spacing: 0.04em;
}
.collage {
  position: relative;
  height: 380px;
  margin: 10px 0;
}
.hero-ring {
  position: absolute;
  left: 50%;
  top: 50%;
  width: 190px;
  height: 190px;
  transform: translate(-50%, -50%);
  border-radius: 50%;
  background: conic-gradient(from 120deg, #ff6b5e, #8b7bff, #38bdf8, #ff6b5e);
  padding: 2px;
  animation: spin-slow 18s linear infinite;
  box-shadow: 0 0 90px rgba(139, 123, 255, 0.45);
}
.hero-ring-inner {
  width: 100%;
  height: 100%;
  border-radius: 50%;
  background: radial-gradient(circle at 35% 30%, #1b1e35, #0b0c16 70%);
  display: flex;
  align-items: center;
  justify-content: center;
}
.hero-ring-inner svg {
  width: 58px;
  height: 58px;
  color: #ffb199;
  animation: spin-slow 18s linear infinite reverse;
}
.float-card {
  position: absolute;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 16px 12px 12px;
  border-radius: 18px;
  background: rgba(20, 23, 38, 0.72);
  border: 1px solid rgba(255, 255, 255, 0.1);
  backdrop-filter: blur(18px);
  box-shadow: 0 20px 40px -22px rgba(0, 0, 0, 0.8);
  animation: float-orb 9s ease-in-out infinite;
  z-index: 3;
}
.float-card b {
  display: block;
  font-size: 13.5px;
  font-weight: 700;
}
.float-card span {
  display: block;
  font-size: 11.5px;
  color: rgba(242, 244, 251, 0.58);
  margin-top: 2px;
}
.fc-icon {
  width: 38px;
  height: 38px;
  border-radius: 12px;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #fff;
  flex-shrink: 0;
}
.fc-icon svg {
  width: 18px;
  height: 18px;
}
.fc-1 { left: 2%; top: 4%; animation-delay: 0s; }
.fc-2 { right: 0%; top: 16%; animation-delay: -2.5s; }
.fc-3 { left: 6%; bottom: 8%; animation-delay: -5s; }
.fc-4 { right: 4%; bottom: 2%; animation-delay: -7s; }
.visual-foot {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 12.5px;
  color: rgba(242, 244, 251, 0.55);
}

.onboard-panel {
  position: relative;
  z-index: 3;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 40px 48px;
  background: linear-gradient(to left, rgba(9, 10, 17, 0.2), rgba(9, 10, 17, 0.55));
}
.panel-card {
  width: min(460px, 100%);
  padding: 34px 34px 28px;
  border-radius: 28px;
  background: rgba(20, 23, 38, 0.72);
  border: 1px solid rgba(255, 255, 255, 0.1);
  backdrop-filter: blur(28px);
  box-shadow: 0 40px 90px -40px rgba(0, 0, 0, 0.9);
}
.adult-chip {
  display: inline-flex;
  align-items: center;
  height: 28px;
  padding: 0 12px;
  border-radius: 99px;
  background: rgba(255, 107, 94, 0.16);
  border: 1px solid rgba(255, 107, 94, 0.3);
  color: #ff9d8f;
  font-size: 12px;
  font-weight: 700;
  letter-spacing: 0.04em;
  margin-bottom: 16px;
}
.panel-card h2 {
  font-size: 26px;
  font-weight: 800;
  letter-spacing: -0.03em;
}
.panel-desc {
  margin-top: 10px;
  font-size: 13.5px;
  line-height: 1.7;
  color: rgba(242, 244, 251, 0.66);
}
.rules {
  list-style: none;
  padding: 0;
  margin: 22px 0;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.rules li {
  display: flex;
  gap: 12px;
}
.rule-icon {
  width: 34px;
  height: 34px;
  border-radius: 11px;
  background: rgba(255, 255, 255, 0.06);
  display: flex;
  align-items: center;
  justify-content: center;
  color: #ffb199;
  flex-shrink: 0;
}
.rule-icon svg {
  width: 16px;
  height: 16px;
}
.rules b {
  font-size: 13px;
  font-weight: 650;
}
.rules p {
  margin-top: 2px;
  font-size: 12px;
  line-height: 1.6;
  color: rgba(242, 244, 251, 0.55);
}
.agree {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 13px 14px;
  border-radius: 14px;
  background: rgba(255, 255, 255, 0.045);
  border: 1px solid rgba(255, 255, 255, 0.09);
  font-size: 12.5px;
  line-height: 1.55;
  color: rgba(242, 244, 251, 0.8);
  cursor: pointer;
  transition: all 0.2s;
  margin-bottom: 18px;
}
.agree.checked {
  border-color: rgba(255, 107, 94, 0.45);
  background: rgba(255, 107, 94, 0.08);
}
.agree input {
  display: none;
}
.agree-box {
  width: 19px;
  height: 19px;
  border-radius: 6px;
  border: 1.5px solid rgba(255, 255, 255, 0.3);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  margin-top: 1px;
  transition: all 0.2s;
}
.agree.checked .agree-box {
  background: linear-gradient(135deg, #ff6b5e, #ff9f6b);
  border-color: transparent;
}
.agree-box svg {
  width: 13px;
  height: 13px;
  color: #fff;
}
.enter-btn {
  width: 100%;
  background: linear-gradient(135deg, #ff6b5e, #ff9f6b);
  color: #fff;
  height: 50px;
  font-size: 15px;
}
.panel-foot {
  margin-top: 12px;
  text-align: center;
  font-size: 11.5px;
  color: rgba(242, 244, 251, 0.4);
}
@media (max-width: 1020px) {
  .onboarding {
    grid-template-columns: 1fr;
    overflow-y: auto;
  }
  .onboard-visual {
    display: none;
  }
}
</style>
