/**
 * Muse Launcher 登录内核 · 前端面板
 *
 * 参考 seekstars306/muse-launcher 的登录流程：
 *   1. 每个账号在自己的隔离 WebView 容器里打开 https://muse.ai/；
 *   2. 页面使用无 WebView 标识的浏览器 UA，正常展示网页登录（邮箱 / 手机 / Google）；
 *   3. 登录态只看隔离 Cookie 罐里的 hatch_sess 会话 Cookie；
 *   4. 检测到会话后把账号标记为已登录并刷新额度，其余功能（协议直连、群聊、同步）保持不变。
 *
 * 这个面板只是登录过程中的向导与状态显示；真正的登录发生在账号隔离 WebView 中，
 * 面板不会阻断右侧账号窗口的交互，也不依赖任何模态框状态机。
 */
import { invoke } from "@tauri-apps/api/core";
import { getLanguage } from "./i18n";

interface MuseLauncherInfo {
  entryUrl: string;
  authCookie: string;
  userAgent: string;
  adsDisabled: boolean;
}

interface MuseLauncherCheck {
  authenticated: boolean;
  accountState: string;
}

export interface MuseLauncherLoginOptions {
  alias?: string;
  onAuthenticated?: (uuid: string) => void;
}

const POLL_INTERVAL_MS = 2000;
const TIMEOUT_MS = 10 * 60 * 1000;

const COPY = {
  zh: {
    title: "Muse Launcher 登录",
    subtitle: "独立隔离 · 仅本机保存登录态",
    desc: "已在独立隔离窗口打开 muse.ai 登录页。每个账号使用自己的 Cookie 罐，互不串号；登录页使用无 WebView 标识的浏览器 UA。",
    steps: [
      "在右侧隔离窗口打开 muse.ai 登录页",
      "用邮箱、手机号或 Google 正常登录",
      "检测到 hatch_sess 会话后自动完成登录",
    ],
    statusOpening: "正在打开隔离登录窗口…",
    statusWaiting: "等待登录：请在隔离窗口的 muse.ai 页面完成登录",
    statusSuccess: "已检测到 hatch_sess 会话，登录成功！正在刷新账号状态…",
    statusTimeout: "等待超时：请点击「重新打开登录页」后再试一次",
    statusErrorPrefix: "打开登录页失败：",
    checkErrorPrefix: "检测登录状态失败：",
    reopen: "重新打开登录页",
    check: "我已完成登录",
    close: "关闭",
    foot: (cookie: string, ads: boolean) =>
      `会话判定：${cookie} 非空 · 广告位：${ads ? "已移除" : "未处理"} · 检测间隔 2 秒`,
    hint: "提示：关闭本面板不会退出登录。登录期间可正常操作账号窗口。",
  },
  en: {
    title: "Muse Launcher Sign-in",
    subtitle: "Isolated profile · session stays on this device",
    desc: "muse.ai is opened in this account's isolated window. Every account keeps its own cookie jar, and the sign-in page uses a normal browser User-Agent without WebView markers.",
    steps: [
      "Open the muse.ai sign-in page in the isolated window",
      "Sign in with email, phone, or Google as usual",
      "Finish automatically once the hatch_sess session is detected",
    ],
    statusOpening: "Opening the isolated sign-in window…",
    statusWaiting: "Waiting for sign-in — complete it on the muse.ai page in the isolated window",
    statusSuccess: "hatch_sess session detected. Signed in! Refreshing account status…",
    statusTimeout: "Timed out — click “Reopen sign-in page” and try again",
    statusErrorPrefix: "Could not open the sign-in page: ",
    checkErrorPrefix: "Could not check sign-in state: ",
    reopen: "Reopen sign-in page",
    check: "I've signed in",
    close: "Close",
    foot: (cookie: string, ads: boolean) =>
      `Session check: non-empty ${cookie} · Ads: ${ads ? "removed" : "untouched"} · Polls every 2s`,
    hint: "Tip: closing this panel does not sign you out. The account window stays usable while you sign in.",
  },
} as const;

type Copy = (typeof COPY)["zh"] | (typeof COPY)["en"];

let styleInjected = false;
let activeController: { close: () => void } | null = null;

function lang(): "zh" | "en" {
  try {
    return getLanguage() === "en" ? "en" : "zh";
  } catch {
    return "zh";
  }
}

function injectStyle(): void {
  if (styleInjected) return;
  styleInjected = true;
  const style = document.createElement("style");
  style.id = "mll-style";
  style.textContent = `
    .mll-root {
      position: fixed;
      left: 12px;
      bottom: 12px;
      z-index: 4000;
      width: min(316px, calc(100vw - 24px));
      max-height: calc(100vh - 24px);
      overflow-y: auto;
      pointer-events: auto;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "PingFang SC", "Microsoft YaHei", sans-serif;
    }
    @media (max-width: 640px) {
      .mll-root {
        left: 10px;
        right: 10px;
        bottom: 10px;
        width: auto;
        max-width: 440px;
        margin: 0 auto;
      }
    }
    .mll-card {
      background: #ffffff;
      color: #0f172a;
      border: 1px solid rgba(15, 23, 42, 0.12);
      border-radius: 16px;
      box-shadow: 0 18px 48px rgba(15, 23, 42, 0.22);
      padding: 14px 14px 12px;
      display: flex;
      flex-direction: column;
      gap: 9px;
      backdrop-filter: blur(14px);
    }
    @media (prefers-color-scheme: dark) {
      .mll-card {
        background: #171d2a;
        color: #e6ecf5;
        border-color: rgba(148, 163, 184, 0.24);
        box-shadow: 0 18px 48px rgba(0, 0, 0, 0.5);
      }
    }
    .mll-head { display: flex; align-items: center; gap: 10px; }
    .mll-logo {
      width: 34px; height: 34px; border-radius: 10px; flex: none;
      display: flex; align-items: center; justify-content: center;
      background: linear-gradient(135deg, #3b82f6, #7c3aed);
      color: #fff; font-weight: 800; font-size: 17px;
    }
    .mll-titles { min-width: 0; flex: 1; }
    .mll-title { font-size: 14px; font-weight: 700; line-height: 1.3; }
    .mll-sub { font-size: 11px; opacity: 0.68; margin-top: 2px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .mll-x {
      border: none; background: transparent; color: inherit; opacity: 0.6;
      font-size: 18px; line-height: 1; cursor: pointer; padding: 4px 6px; border-radius: 8px;
    }
    .mll-x:hover { opacity: 1; background: rgba(127, 127, 127, 0.14); }
    .mll-desc { font-size: 12px; line-height: 1.55; opacity: 0.86; }
    .mll-steps { margin: 0; padding: 0 0 0 18px; font-size: 12px; line-height: 1.6; opacity: 0.86; }
    .mll-status {
      display: flex; align-items: flex-start; gap: 8px;
      font-size: 12px; line-height: 1.45; font-weight: 600;
      border-radius: 10px; padding: 8px 10px;
      background: rgba(59, 130, 246, 0.1); color: #1d4ed8;
    }
    @media (prefers-color-scheme: dark) {
      .mll-status { background: rgba(59, 130, 246, 0.18); color: #93c5fd; }
    }
    .mll-status.is-success { background: rgba(22, 163, 74, 0.14); color: #15803d; }
    .mll-status.is-error, .mll-status.is-timeout { background: rgba(220, 38, 38, 0.12); color: #b91c1c; }
    @media (prefers-color-scheme: dark) {
      .mll-status.is-success { background: rgba(22, 163, 74, 0.2); color: #86efac; }
      .mll-status.is-error, .mll-status.is-timeout { background: rgba(220, 38, 38, 0.2); color: #fca5a5; }
    }
    .mll-dot {
      width: 8px; height: 8px; border-radius: 999px; margin-top: 4px; flex: none;
      background: currentColor;
    }
    .mll-status.is-waiting .mll-dot { animation: mll-pulse 1.2s ease-in-out infinite; }
    @keyframes mll-pulse { 0%, 100% { opacity: 0.25; } 50% { opacity: 1; } }
    .mll-actions { display: flex; gap: 8px; flex-wrap: wrap; }
    .mll-btn {
      flex: 1; min-width: 118px; cursor: pointer;
      border: 1px solid rgba(15, 23, 42, 0.18); background: transparent; color: inherit;
      border-radius: 10px; padding: 8px 10px; font-size: 12px; font-weight: 600;
    }
    .mll-btn:hover { background: rgba(127, 127, 127, 0.12); }
    .mll-btn:disabled { opacity: 0.5; cursor: default; }
    @media (prefers-color-scheme: dark) {
      .mll-btn { border-color: rgba(148, 163, 184, 0.3); }
    }
    .mll-btn-primary { background: #2563eb; border-color: #2563eb; color: #fff; }
    .mll-btn-primary:hover { background: #1d4ed8; }
    .mll-foot { font-size: 10.5px; line-height: 1.5; opacity: 0.62; word-break: break-word; }
    .mll-hint { font-size: 10.5px; line-height: 1.5; opacity: 0.62; }
    .muse-launcher-login-glyph {
      display: inline-flex; width: 16px; height: 16px; border-radius: 5px;
      align-items: center; justify-content: center;
      background: linear-gradient(135deg, #3b82f6, #7c3aed);
      color: #fff; font-size: 11px; font-weight: 800; line-height: 1;
    }
    .muse-launcher-login-btn { position: relative; }
  `;
  document.head.appendChild(style);
}

function escapeText(raw: string): string {
  return raw.replace(/[&<>"']/g, (ch) => {
    switch (ch) {
      case "&":
        return "&amp;";
      case "<":
        return "&lt;";
      case ">":
        return "&gt;";
      case '"':
        return "&quot;";
      default:
        return "&#39;";
    }
  });
}

function errorText(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object" && "message" in err) {
    return String((err as { message?: unknown }).message ?? err);
  }
  return String(err);
}

/**
 * 打开 Muse Launcher 登录面板并启动该账号的隔离登录流程。
 * 重复调用会先关闭旧面板。
 */
export function openMuseLauncherLogin(uuid: string, options: MuseLauncherLoginOptions = {}): void {
  if (!uuid || !/^[0-9a-fA-F-]{8,}$/.test(uuid)) return;
  if (activeController) activeController.close();
  injectStyle();

  const copy: Copy = COPY[lang()];
  const root = document.createElement("div");
  root.className = "mll-root";
  root.id = "mll-root";
  root.setAttribute("role", "dialog");
  root.setAttribute("aria-label", copy.title);
  root.innerHTML = `
    <div class="mll-card">
      <div class="mll-head">
        <div class="mll-logo" aria-hidden="true">M</div>
        <div class="mll-titles">
          <div class="mll-title">${escapeText(copy.title)}</div>
          <div class="mll-sub">${escapeText(copy.subtitle)}${options.alias ? ` · ${escapeText(options.alias)}` : ""}</div>
        </div>
        <button class="mll-x" type="button" data-mll-action="close" aria-label="${escapeText(copy.close)}">×</button>
      </div>
      <div class="mll-desc">${escapeText(copy.desc)}</div>
      <ol class="mll-steps">${copy.steps.map((s) => `<li>${escapeText(s)}</li>`).join("")}</ol>
      <div class="mll-status is-opening" data-mll-status>
        <span class="mll-dot" aria-hidden="true"></span>
        <span data-mll-status-text>${escapeText(copy.statusOpening)}</span>
      </div>
      <div class="mll-actions">
        <button class="mll-btn mll-btn-primary" type="button" data-mll-action="reopen">${escapeText(copy.reopen)}</button>
        <button class="mll-btn" type="button" data-mll-action="check">${escapeText(copy.check)}</button>
      </div>
      <div class="mll-foot" data-mll-foot>${escapeText(copy.foot("hatch_sess", true))}</div>
      <div class="mll-hint">${escapeText(copy.hint)}</div>
    </div>
  `;
  document.body.appendChild(root);

  const statusEl = root.querySelector<HTMLElement>("[data-mll-status]")!;
  const statusTextEl = root.querySelector<HTMLElement>("[data-mll-status-text]")!;
  const footEl = root.querySelector<HTMLElement>("[data-mll-foot]")!;
  const reopenBtn = root.querySelector<HTMLButtonElement>('[data-mll-action="reopen"]')!;

  const state = {
    closed: false,
    authenticated: false,
    polling: false,
    starting: false,
    timer: null as number | null,
    startedAt: Date.now(),
    succeededAt: 0,
  };

  const setStatus = (kind: "opening" | "waiting" | "success" | "error" | "timeout", text: string) => {
    statusEl.className = `mll-status is-${kind}`;
    statusTextEl.textContent = text;
  };

  const clearTimer = () => {
    if (state.timer !== null) {
      window.clearTimeout(state.timer);
      state.timer = null;
    }
  };

  const close = () => {
    if (state.closed) return;
    state.closed = true;
    clearTimer();
    document.removeEventListener("keydown", onKeydown);
    document.removeEventListener("visibilitychange", onVisibility);
    root.remove();
    if (activeController === controller) activeController = null;
  };

  const onKeydown = (ev: KeyboardEvent) => {
    if (ev.key === "Escape") {
      ev.preventDefault();
      close();
    }
  };

  const finish = () => {
    if (state.authenticated) return;
    state.authenticated = true;
    state.succeededAt = Date.now();
    clearTimer();
    setStatus("success", copy.statusSuccess);
    window.dispatchEvent(
      new CustomEvent("maam-muse-launcher-authenticated", { detail: { uuid } })
    );
    try {
      options.onAuthenticated?.(uuid);
    } catch {
      /* 忽略回调异常，避免影响面板收尾 */
    }
    window.setTimeout(() => {
      if (!state.closed) close();
    }, 1800);
  };

  const schedule = (delay = POLL_INTERVAL_MS) => {
    clearTimer();
    if (state.closed || state.authenticated) return;
    state.timer = window.setTimeout(() => {
      state.timer = null;
      void poll();
    }, delay);
  };

  const poll = async (): Promise<void> => {
    if (state.closed || state.authenticated || state.polling) return;
    if (Date.now() - state.startedAt > TIMEOUT_MS) {
      setStatus("timeout", copy.statusTimeout);
      return;
    }
    state.polling = true;
    try {
      const res = await invoke<MuseLauncherCheck>("check_muse_launcher_login", { uuid });
      if (state.closed) return;
      if (res && res.authenticated) {
        finish();
        return;
      }
      if (!state.starting) {
        setStatus("waiting", copy.statusWaiting);
      }
      schedule();
    } catch (err) {
      if (state.closed) return;
      setStatus("error", `${copy.checkErrorPrefix}${errorText(err)}`);
      schedule(POLL_INTERVAL_MS * 2);
    } finally {
      state.polling = false;
    }
  };

  const start = async (): Promise<void> => {
    if (state.closed || state.starting) return;
    if (state.authenticated) return;
    state.starting = true;
    state.startedAt = Date.now();
    clearTimer();
    setStatus("opening", copy.statusOpening);
    reopenBtn.disabled = true;
    try {
      await invoke("start_muse_launcher_login", { uuid });
      if (state.closed) return;
      state.starting = false;
      setStatus("waiting", copy.statusWaiting);
      schedule(1200);
    } catch (err) {
      if (state.closed) return;
      state.starting = false;
      setStatus("error", `${copy.statusErrorPrefix}${errorText(err)}`);
    } finally {
      reopenBtn.disabled = false;
    }
  };

  const onVisibility = () => {
    if (document.visibilityState === "visible" && !state.closed && !state.authenticated) {
      void poll();
    }
  };

  const controller = { close };
  activeController = controller;

  root.addEventListener("click", (ev) => {
    const target = ev.target as HTMLElement | null;
    const actionEl = target?.closest<HTMLElement>("[data-mll-action]");
    if (!actionEl) return;
    ev.preventDefault();
    ev.stopPropagation();
    switch (actionEl.dataset.mllAction) {
      case "close":
        close();
        break;
      case "reopen":
        state.authenticated = false;
        void start();
        break;
      case "check":
        state.startedAt = Date.now();
        void poll();
        break;
      default:
        break;
    }
  });
  document.addEventListener("keydown", onKeydown);
  document.addEventListener("visibilitychange", onVisibility);

  // 拉取内核静态信息用于页脚展示（失败不影响登录流程）。
  void invoke<MuseLauncherInfo>("get_muse_launcher_info")
    .then((info) => {
      if (!state.closed && info) {
        footEl.textContent = copy.foot(info.authCookie || "hatch_sess", Boolean(info.adsDisabled));
      }
    })
    .catch(() => {});

  void start();
}
