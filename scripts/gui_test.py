import json
import os
import subprocess
import time
import urllib.request
from pathlib import Path

from playwright.sync_api import sync_playwright

out = Path("gui-test-results")
out.mkdir(exist_ok=True)
results = []
# Local CDP requests must not use runner HTTP proxies.
os.environ["NO_PROXY"] = ",".join(filter(None, [os.environ.get("NO_PROXY"), "127.0.0.1", "localhost"]))
opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
env = os.environ.copy()
env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = "--remote-debugging-port=9222 --remote-debugging-address=127.0.0.1"
env["WEBVIEW2_USER_DATA_FOLDER"] = str((out.parent / "gui-webview-profile").resolve())
log = (out / "application.log").open("wb")
app = subprocess.Popen(["target/release/winview-app.exe"], env=env, stdout=log, stderr=subprocess.STDOUT)
page = None

def check(name, action):
    try:
        action()
        page.screenshot(path=str(out / (name + ".png")))
        results.append({"test": name, "status": "pass"})
    except Exception as exc:
        results.append({"test": name, "status": "fail", "error": str(exc)})
        if page:
            try:
                page.screenshot(path=str(out / (name + "-failed.png")), timeout=5000)
            except Exception:
                pass
        raise

def collect(category):
    page.locator(f'[data-category="{category}"]').click()
    page.locator("#collect-button").click()
    page.wait_for_function("!document.querySelector('#collect-button').disabled", timeout=120000)
    assert page.locator("#runtime-status").get_attribute("data-state") != "error"
    assert page.locator("#export-button").is_enabled()

def inventory():
    page.locator("#csv-mode").select_option("inventory")
    page.locator("#export-button").click()
    dialog = page.locator("#inventory-dialog")
    dialog.wait_for(state="visible")
    assert dialog.locator("input").evaluate_all("(els) => els.map(e => e.name)") == [
        "managementNumber", "company", "site", "department", "user", "location"
    ]
    for name, value in {
        "managementNumber": "TEST-001", "company": "テスト会社",
        "site": "本社", "department": "総務部", "user": "テスト使用者",
        "location": "事務室"
    }.items():
        dialog.locator(f'input[name="{name}"]').fill(value)

def cancel():
    page.locator('#inventory-dialog button[value="cancel"]').click()
    page.locator("#inventory-dialog").wait_for(state="hidden")
    assert page.locator("#export-button").is_enabled()

try:
    last_error = None
    for _ in range(90):
        try:
            with opener.open("http://127.0.0.1:9222/json/version", timeout=2):
                break
        except OSError as exc:
            last_error = exc
            if app.poll() is not None:
                raise RuntimeError("Application exited before WebView was ready")
            time.sleep(1)
    else:
        raise RuntimeError(f"WebView2 debugging endpoint unavailable; app exit={app.poll()}; last error={last_error}")
    with sync_playwright() as p:
        browser = p.chromium.connect_over_cdp("http://127.0.0.1:9222", timeout=15000)
        page = browser.contexts[0].pages[0]
        page.wait_for_function("document.querySelector('#runtime-status')?.dataset.state === 'success'", timeout=60000)
        check("01-startup", lambda: None)
        for index, category in enumerate(["pc", "cpu", "network"], 2):
            check(f"0{index}-{category}", lambda category=category: collect(category))
        check("05-inventory-input", inventory)
        check("06-inventory-cancel", cancel)
        check("07-japanese-mode", lambda: page.locator("#csv-mode").select_option("japanese"))
        check("08-detail-mode", lambda: page.locator("#csv-mode").select_option("detail"))
except Exception as exc:
    results.append({"test": "suite", "status": "fail", "error": str(exc)})
    with (out / "diagnostics.txt").open("w", encoding="utf-8") as diagnostic:
        diagnostic.write(f"Application PID: {app.pid}; exit: {app.poll()}\n")
        for command in [["tasklist", "/FI", "IMAGENAME eq msedgewebview2.exe"], ["netstat", "-ano"]]:
            result = subprocess.run(command, capture_output=True, text=True, errors="replace", timeout=15)
            diagnostic.write(result.stdout + result.stderr)
            if command[0] == "tasklist":
                print(result.stdout, flush=True)
            else:
                print("\n".join(line for line in result.stdout.splitlines() if ":9222" in line), flush=True)
    try:
        from PIL import ImageGrab
        ImageGrab.grab(all_screens=True).save(out / "desktop-failed.png")
    except Exception as capture_error:
        results.append({"test": "desktop-capture", "status": "fail", "error": str(capture_error)})
    raise
finally:
    (out / "results.json").write_text(json.dumps(results, ensure_ascii=False, indent=2), encoding="utf-8")
    app.terminate()
    try:
        app.wait(timeout=10)
    except subprocess.TimeoutExpired:
        app.kill()
        app.wait()
    log.close()
