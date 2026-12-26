import json
import os
import subprocess
import time
import urllib.request
from pathlib import Path

from playwright.sync_api import sync_playwright
from pywinauto import Desktop
from pywinauto.findwindows import ElementNotFoundError
from pywinauto.controls.hwndwrapper import InvalidWindowHandle
from PIL import ImageGrab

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
    for _ in range(15):
        try:
            with opener.open("http://127.0.0.1:9222/json/version", timeout=2):
                break
        except OSError as exc:
            last_error = exc
            if app.poll() is not None:
                raise RuntimeError("Application exited before WebView was ready")
            time.sleep(1)
    else:
        # Native UI Automation does not depend on the WebView debugging port.
        window = Desktop(backend="uia").window(process=app.pid, title="WinView Tool")
        window.wait("visible", timeout=30)
        window.wrapper_object().maximize()
        time.sleep(1)
        print(f"Window bounds: {window.rectangle()}; desktop: {ImageGrab.grab().size}", flush=True)
        def native_capture(name):
            rect = window.rectangle()
            ImageGrab.grab(bbox=(rect.left, rect.top, rect.right, rect.bottom), all_screens=True).save(out / (name + ".png"))
        def native_check(name, action):
            try:
                action()
                native_capture(name)
                results.append({"test": name, "status": "pass", "backend": "uia"})
            except Exception as exc:
                results.append({"test": name, "status": "fail", "backend": "uia", "error": str(exc)})
                native_capture(name + "-failed")
                import contextlib
                with (out / (name + "-controls.txt")).open("w", encoding="utf-8") as stream:
                    with contextlib.redirect_stdout(stream):
                        window.print_control_identifiers()
                print((out / (name + "-controls.txt")).read_text(encoding="utf-8"), flush=True)
                raise
        def native_button(name):
            control = window.child_window(title=name, control_type="Button")
            control.wait("enabled", timeout=120)
            window.set_focus()
            control.wrapper_object().click_input()
        def native_collect(category):
            tab = window.child_window(title=category, control_type="TabItem")
            tab.wait("visible", timeout=30)
            window.set_focus()
            tab.wrapper_object().click_input()
            time.sleep(0.5)
            native_button("調査開始")
            time.sleep(1)
            native_capture("collection-started-" + category)
            deadline = time.monotonic() + 120
            while time.monotonic() < deadline:
                statuses = [control.window_text() for control in window.descendants()
                            if any(word in control.window_text() for word in ("調査中", "完了", "失敗", "Rustとの接続"))]
                print(f"Collection status: {statuses[:12]}", flush=True)
                if any("失敗" in status for status in statuses):
                    raise RuntimeError(f"Application reported collection failure: {statuses[:12]}")
                if any("完了" in status and category in status for status in statuses):
                    return
                time.sleep(5)
            raise RuntimeError("Collection completion not detected")
        native_check("01-startup-native", lambda: None)
        for index, category in enumerate(["PC情報", "CPU", "Network"], 2):
            native_check(f"0{index}-native", lambda category=category: native_collect(category))
        def native_export_ready():
            # Switch to the smaller PC result table before locating footer controls.
            window.child_window(title="PC情報", control_type="TabItem").wrapper_object().click_input()
            export = window.child_window(auto_id="export-button", control_type="Button")
            export.wait("enabled", timeout=30)
        native_check("05-export-ready-native", native_export_ready)
        def native_mode(label):
            combo = window.child_window(auto_id="csv-mode", control_type="ComboBox")
            combo.wait("enabled", timeout=30)
            control = combo.wrapper_object()
            from pywinauto.keyboard import send_keys
            window.set_focus()
            rect = control.rectangle()
            print(f"CSV mode bounds: {rect}; offscreen: {control.element_info.element.CurrentIsOffscreen}", flush=True)
            control.iface_expand_collapse.Expand()
            time.sleep(0.5)
            native_capture("csv-mode-expanded")
            print(f"Expanded state: {control.iface_expand_collapse.CurrentExpandCollapseState}", flush=True)
            print(f"Expanded children: {[(x.friendly_class_name(), x.window_text()) for x in control.descendants()]}", flush=True)
            try:
                control.select(label)
            except IndexError:
                pass
            if combo.wrapper_object().iface_value.CurrentValue == label:
                return
            index = ["日本語CSV", "PC管理台帳CSV", "詳細CSV（従来形式）"].index(label)
            send_keys("{HOME}" + "{DOWN}" * index + "{ENTER}", pause=0.2)
            time.sleep(0.5)
            control = combo.wrapper_object()
            selected = control.iface_value.CurrentValue
            assert selected == label, f"CSV mode mismatch: expected {label}, got {selected}"
        def native_inventory():
            native_mode("PC管理台帳CSV")
            deadline = time.monotonic() + 30
            while time.monotonic() < deadline:
                # Re-enumerate after the footer reflows when inventory mode is selected.
                buttons = window.descendants(control_type="Button")
                export = next((button for button in buttons
                               if button.element_info.automation_id == "export-button"
                               and button.window_text() == "CSV保存"), None)
                if export is not None and export.is_enabled():
                    print(f"Inventory export bounds: {export.rectangle()}", flush=True)
                    export.invoke()
                    break
                time.sleep(0.5)
            else:
                raise RuntimeError("Inventory CSV export button not ready after mode change")
            window.child_window(title="キャンセル", control_type="Button").wait("visible", timeout=30)
            fields = [("管理番号", "TEST-001"), ("会社名", "テスト会社"), ("拠点", "本社"),
                      ("所属部署", "総務部"), ("使用者", "テスト使用者"), ("設置場所", "事務室")]
            for label, value in fields:
                edit = window.child_window(title=label, control_type="Edit").wrapper_object()
                edit.set_edit_text(value)
                assert edit.get_value() == value, f"Inventory value mismatch: {label}"
        def native_cancel():
            window.child_window(title="キャンセル", control_type="Button").wrapper_object().invoke()
            window.child_window(title="キャンセル", control_type="Button").wait_not("visible", timeout=30)
            window.child_window(auto_id="export-button", control_type="Button").wait("enabled", timeout=30)
        native_check("06-inventory-input-native", native_inventory)
        native_check("07-inventory-cancel-native", native_cancel)
        native_check("08-japanese-mode-native", lambda: native_mode("日本語CSV"))
        native_check("09-detail-mode-native", lambda: native_mode("詳細CSV（従来形式）"))
        raise RuntimeError("Native inventory smoke tests completed; CSV file save and field order remain untested")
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
