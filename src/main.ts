import "./style.css";
import { invoke } from "@tauri-apps/api/core";

const app = document.querySelector<HTMLDivElement>("#app");

if (!app) {
  throw new Error("アプリケーションのルート要素が見つかりません。");
}

app.innerHTML = `
  <main class="shell">
    <header class="header">
      <div>
        <p class="eyebrow">WINDOWS SYSTEM INFORMATION & DIAGNOSTICS</p>
        <h1>WinView Tool</h1>
      </div>
      <span class="version">初期開発版</span>
    </header>
    <section class="welcome">
      <h2>Windows総合調査ツール</h2>
      <p>調査エンジンの初期化を確認しています。</p>
      <output id="runtime-status" aria-live="polite">Rustとの接続を確認中...</output>
    </section>
  </main>
`;

const status = document.querySelector<HTMLOutputElement>("#runtime-status");

async function checkRuntime(): Promise<void> {
  if (!status) return;

  try {
    const message = await invoke<string>("app_status");
    status.textContent = message;
    status.dataset.state = "success";
  } catch {
    status.textContent = "Rustとの接続を確認できませんでした。Tauriアプリとして起動してください。";
    status.dataset.state = "error";
  }
}

void checkRuntime();
