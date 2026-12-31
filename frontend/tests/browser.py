"""Run via bash tests/browser.sh. All requests are intercepted."""
import os
import shutil
import sys
import time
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
    browser.close()
    print("Browser checks passed")
