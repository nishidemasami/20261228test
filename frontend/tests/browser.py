"""Run via bash tests/browser.sh. All requests are intercepted."""
import os
import shutil
import sys
import time
from datetime import datetime, timezone
from email.utils import format_datetime
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

root = Path(sys.argv[1])
work = dict(id="1", title="Mock", code="mock", theme="ink", source="", credit="", note="")
posts = []


def route_request(route):
    path = urlsplit(route.request.url).path
    if route.request.method == "POST":
        posts.append(route)
    elif path.startswith("/api/"):
        route.fulfill(json=[work, dict(work, id="2")] if path == "/api/works" else [])
    elif path == "/" or path.startswith("/_next/"):
        route.fulfill(path=root / (path.lstrip("/") or "index.html"))
    else:
        route.abort()


def login(user):
    page.get_by_text("ログイン・登録").click()
    field("email").fill(user + "@example.invalid")
    field("password").fill("mock")
    page.get_by_role("button", name="ログイン", exact=True).click()
    page.get_by_text("＋ 作品を投稿").click()
    for name in ("title", "source", "credit", "note"):
        expect(field(name)).to_have_value("")
    expect(field("code")).to_have_value("")
    expect(field("theme")).to_have_value("ink")
    expect(page.locator("details pre.ink")).not_to_contain_text("draft")
    for comment_input in page.locator('[name="text"]').all():
        expect(comment_input).to_have_value("")


def field(name, index=0):
    return page.locator(f'[name="{name}"]').nth(index)


def fill(user):
    data = dict(title=user, code="draft" + user, source="https://example.invalid/",
                credit=user, note=user, theme="forest")
    for key, value in data.items():
        if key == "theme":
            field(key).select_option(value)
        else:
            field(key).fill(value)
    field("text", 0).fill(user)
    field("text", 1).fill(user + "2")
    return data


def submit(button):
    with page.expect_request(lambda req: req.method == "POST"):
        button.click()
    deadline = time.monotonic() + 5
    while not posts:
        assert time.monotonic() < deadline, "POST was not intercepted"
        page.wait_for_timeout(10)
    return posts.pop()


def find_browser():
    if env := os.getenv("CHROMIUM"):
        return env
    for candidate in ("chromium", "chromium-browser", "google-chrome"):
        if found := shutil.which(candidate):
            return found
    return None


with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=find_browser())
    page = browser.new_page()
    page.route("**/*", route_request)
    page.goto("http://localhost/")
    comments_toggles = page.get_by_text("コメントを見る")
    expect(comments_toggles).to_have_count(2)
    for summary in comments_toggles.all():
        summary.click()
    publish = page.get_by_text("公開する")
    comment = page.get_by_text("コメントを投稿").first
    status = page.get_by_role("status")
    logout = page.get_by_text("ログアウト", exact=True)
    login("a")
    fill("a")
    logout.click()
    login("b")
    for button in (publish, comment):
        fill("b")
        page.evaluate("sessionStorage.expired = 'yes'")
        button.click()
        expect(status).to_contain_text("再度ログイン")
        assert not posts
        login("b")
        fill("b")
        submit(button).fulfill(status=401, json={})
        expect(status).to_contain_text("再度ログイン")
        expect(logout).to_have_count(0)
        assert page.evaluate("sessionStorage.length") == 0
        login("b")
        data = fill("b")
        for code in (400, 404, 429, None, 201):
            pending = submit(button)
            assert pending.request.post_data_json == (data if button == publish else {"text": "b"})
            expect(status).to_have_count(0)
            buttons = page.locator("main details form button").all()
            assert len(buttons) == 3
            for control in buttons:
                expect(control).to_be_disabled()
            if button == publish:
                for name in data:
                    expect(field(name)).to_be_disabled()
                expect(field("text", 0)).to_be_enabled()
                expect(field("text", 1)).to_be_enabled()
            else:
                expect(field("text", 0)).to_be_disabled()
                expect(field("text", 1)).to_be_enabled()
                for name in data:
                    expect(field(name)).to_be_enabled()
            button.evaluate("el => el.form.requestSubmit()")
            if code:
                pending.fulfill(status=code, json={})
            else:
                pending.abort()
            expect(status).to_contain_text("投稿しました" if code == 201 else "投稿できません")
            expect(button).to_be_enabled()
            assert not posts
            for name, value in dict(data, text="b").items():
                if code == 201 and ((name == "text") == (button == comment)):
                    value = "ink" if name == "theme" else ""
                expect(field(name)).to_have_value(value)
            expect(field("text", 1)).to_have_value("b2")
        logout.click()
        login("b")
    fill("b")
    old = submit(publish)
    logout.click()
    login("c")
    fill("c")
    old.fulfill(status=401, json={})
    expect(logout).to_have_count(1)
    expect(status).not_to_contain_text("再度ログイン")
    expect(field("code")).to_have_value("draftc")
    current = submit(publish)
    assert current.request.post_data_json["code"] == "draftc"
    assert current.request.headers["authorization"] == "Bearer c@example.invalid"
    current.fulfill(status=201, json={})
    expect(status).to_contain_text("投稿しました")
    page.close()
    page = browser.new_page()
    page.clock.install()
    page.route("**/*", route_request)
    works = "/api/works"
    notes = works + "/1/comments"
    counts = {works: 0, notes: 0}
    age = "0"
    date_header = None
    error = False
    notes_error = False

    def gallery(route):
        path = urlsplit(route.request.url).path
        if route.request.method == "POST":
            return route_request(route)
        counts[path] += 1
        version = str(counts[path])
        data = ([dict(work, title="作品" + version)] if path == works else
                [] if version == "1" else [dict(id=version, text="感想" + version)])
        headers = {}
        if age is not None:
            headers["Age"] = age
        if date_header is not None:
            headers["Date"] = date_header
        failed = error or (notes_error and path == notes)
        route.fulfill(status=503 if failed else 200, headers=headers, json=data)

    page.route("**/api/**", gallery)
    page.goto("http://localhost/")
    toggle = page.get_by_text("コメントを見る")
    toggle.click()
    empty = page.get_by_text("まだコメントはありません。")
    expect(empty).to_be_visible()
    login("ttl")
    field("text").fill("投稿")
    submit(page.get_by_text("コメントを投稿")).fulfill(status=201, json={})
    expect(page.get_by_role("status")).to_contain_text("投稿しました")
    toggle.click()
    toggle.click()
    page.clock.fast_forward(3500000)
    expect(empty).to_be_visible()
    assert counts == {works: 1, notes: 1}
    field("text").fill("下書き")
    saving = submit(page.get_by_text("コメントを投稿"))
    age = "3590"
    page.clock.fast_forward(200000)
    expect(page.get_by_text("作品2", exact=True)).to_be_visible()
    expect(page.get_by_text("感想2")).to_be_visible()
    expect(field("text")).to_be_disabled()
    saving.fulfill(status=429, json={})
    expect(field("text")).to_be_enabled()
    expect(field("text")).to_have_value("下書き")
    toggle.click()
    expect(field("text")).to_be_hidden()
    age = "0"
    page.clock.fast_forward(11000)
    expect(page.get_by_text("作品3", exact=True)).to_be_visible()
    assert counts == {works: 3, notes: 2}
    toggle.click()
    expect(page.get_by_text("感想3")).to_be_visible()
    page.evaluate("""() => {
      Object.defineProperty(document, 'hidden', {value: true, configurable: true})
      document.dispatchEvent(new Event('visibilitychange'))
    }""")
    page.clock.fast_forward(3700000)
    assert counts == {works: 3, notes: 3}
    error = True
    page.evaluate("""() => {
      delete document.hidden
      document.dispatchEvent(new Event('visibilitychange'))
      window.dispatchEvent(new Event('pageshow'))
    }""")
    works_alert = page.get_by_role("alert").filter(has_text="投稿を取得できません")
    expect(works_alert).to_be_visible()
    expect(page.get_by_text("作品3", exact=True)).to_be_hidden()
    expect(page.get_by_text("感想3")).to_be_hidden()
    assert counts[works] == 4
    error = False
    age = "3600"
    works_alert.get_by_text("再取得").click()
    expect(works_alert).to_be_visible()
    page.clock.fast_forward(3700000)
    assert counts[works] == 5
    age = "0"
    works_alert.get_by_text("再取得").click()
    expect(page.get_by_text("作品6", exact=True)).to_be_visible()
    expect(page.get_by_text("感想4")).to_be_visible()
    expect(field("text")).to_have_value("下書き")
    # Comment-only failure and retry button.
    notes_error = True
    page.clock.fast_forward(3700000)
    expect(page.get_by_text("作品7", exact=True)).to_be_visible()
    notes_error_box = page.locator("article details").get_by_text("読み込めませんでした")
    expect(notes_error_box).to_be_visible()
    notes_error = False
    next_notes = counts[notes] + 1
    page.locator("article details").get_by_role("button", name="再取得").click()
    expect(page.get_by_text("感想" + str(next_notes))).to_be_visible()
    # Comment failure also recovers when closed and reopened.
    notes_error = True
    page.clock.fast_forward(3700000)
    expect(notes_error_box).to_be_visible()
    notes_error = False
    next_notes = counts[notes] + 1
    toggle.click()
    toggle.click()
    expect(page.get_by_text("感想" + str(next_notes))).to_be_visible()
    # Consecutive short-TTL responses stop automatic refresh.
    age = "3590"
    next_works = counts[works] + 1
    page.clock.fast_forward(3700000)
    expect(page.get_by_text("作品" + str(next_works), exact=True)).to_be_visible()
    page.clock.fast_forward(11000)
    expect(works_alert).to_be_visible()
    works_count_after_loop_guard = counts[works]
    page.clock.fast_forward(3700000)
    assert counts[works] == works_count_after_loop_guard
    # Invalid Age header is rejected.
    age = "-1"
    works_alert.get_by_text("再取得").click()
    expect(works_alert).to_be_visible()
    # Date header fallback when Age is omitted, then fresh assumption when both omitted.
    now_ms = page.evaluate("Date.now()")
    age = None
    date_header = format_datetime(
        datetime.fromtimestamp(now_ms / 1000 - 3590, timezone.utc), usegmt=True
    )
    works_after_date = counts[works] + 1
    works_alert.get_by_text("再取得").click()
    expect(page.get_by_text("作品" + str(works_after_date), exact=True)).to_be_visible()
    date_header = None
    works_after_fresh = works_after_date + 1
    page.clock.fast_forward(11000)
    expect(page.get_by_text("作品" + str(works_after_fresh), exact=True)).to_be_visible()
    page.clock.fast_forward(3500000)
    assert counts[works] == works_after_fresh
    browser.close()
    print("Browser checks passed")
