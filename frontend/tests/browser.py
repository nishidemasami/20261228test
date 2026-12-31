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


def cache_headers(now, ttl=3540):
    return {"X-Gallery-Expires": str(int(now) + 3540),
            "Cache-Control": f"public, max-age=0, s-maxage={ttl}, must-revalidate, stale-if-error=0",
            "Age": "0"}


def route_request(route):
    path = urlsplit(route.request.url).path
    if route.request.method == "POST":
        posts.append(route)
    elif path.startswith("/api/"):
        route.fulfill(headers=cache_headers(time.time()), json=[work, dict(work, id="2")] if path == "/api/works" else [])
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
    for name, limit in (("title", 80), ("credit", 200), ("note", 800),
                        ("text", 800), ("code", 6000)):
        control = field(name)
        button = comment if name == "text" else publish
        for exact in ("漢𠮷😀" + "字" * (limit - 5), "𠮷" * (limit // 2)):
            control.fill(exact)
            assert control.evaluate("el => el.checkValidity()")
            for extra in ("字", "𠮷"):
                control.fill(exact + extra)
                expect(control).to_have_value(exact + extra)
                assert "超過" in control.evaluate("el => el.validationMessage")
                button.click()
                assert not posts
        control.fill("a")
    prefix = "https://example.org/"
    # ECMAScript trim removes U+FEFF but keeps U+0085, unlike Rust str::trim.
    for name in ("title", "credit", "note", "code", "text"):
        control = field(name)
        control.fill("\ufeff")
        assert not control.evaluate("el => el.checkValidity()"), name
        control.fill("\u0085")
        assert control.evaluate("el => el.checkValidity()"), name

    field("source").fill("\u0085" + prefix)
    assert not field("source").evaluate("el => el.checkValidity()")
    for raw, normalized in (("\ufeffHTTPS://EXAMPLE.ORG\ufeff", prefix),
                            (prefix + "\u0085", prefix + "%C2%85")):
        field("source").fill(raw)
        request = submit(publish)
        data = request.request.post_data_json
        assert data["source"] == normalized
        for name in ("title", "credit", "note", "code"):
            assert data[name] == "\u0085", name
        request.fulfill(status=429, json={})
        expect(publish).to_be_enabled()
    request = submit(comment)
    assert request.request.post_data_json == {"text": "\u0085"}
    request.fulfill(status=429, json={})
    expect(comment).to_be_enabled()
    fill("a")

    for invalid in ("https:example.org", "https://user@example.org", "https://@example.org",
                    "http://example.org", "https:///path", "https://\t/example.org",
                    "https://ex\tample.org/", prefix + "和" * 480,
                    prefix + "a" * (501 - len(prefix))):
        field("source").fill(invalid)
        expect(field("source")).to_have_value(invalid)
        assert not field("source").evaluate("el => el.checkValidity()")
        publish.click()
        assert not posts
    for length in (499, 500):
        url = prefix + "a" * (length - len(prefix))
        field("source").fill("  " + url.replace("https://example.org", "HTTPS://EXAMPLE.ORG") + "  ")
        request = submit(publish)
        assert request.request.post_data_json["source"] == url
        request.fulfill(status=429, json={})
        expect(status).to_contain_text("投稿できません")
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

    overrides = {}

    def gallery(route):
        path = urlsplit(route.request.url).path
        if route.request.method == "POST":
            return route_request(route)
        counts[path] += 1
        version = str(counts[path])
        data = ([dict(work, title="作品" + version)] if path == works else
                [] if version == "1" else [dict(id=version, text="感想" + version)])
        headers = cache_headers(page.evaluate("Date.now()/1000"))
        del headers["Age"]
        headers.update(overrides)
        headers = {k: v for k, v in headers.items() if v is not None}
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
    age = "3530"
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
    age = "3530"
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
    # Date header fallback when Age is omitted, then fail closed when both omitted.
    now_ms = page.evaluate("Date.now()")
    age = None
    date_header = format_datetime(
        datetime.fromtimestamp(now_ms / 1000 - 3530, timezone.utc), usegmt=True
    )
    works_after_date = counts[works] + 1
    works_alert.get_by_text("再取得").click()
    expect(page.get_by_text("作品" + str(works_after_date), exact=True)).to_be_visible()
    date_header = None
    page.clock.fast_forward(11000)
    expect(works_alert).to_be_visible()
    for bad_date in ("Invalid Date", "2026-12-31T00:00:00Z"):
        date_header = bad_date
        with page.expect_response("**/api/works"):
            works_alert.get_by_text("再取得").click()
        expect(works_alert).to_be_visible()
    date_header = None
    age = "0"
    for key, value in (("Cache-Control", None), ("Cache-Control", "max-age=3600"),
                       ("Cache-Control", "s-maxage=0"), ("Cache-Control", "s-maxage=3541"),
                       ("Cache-Control", "public, max-age=0, s-maxage=3600"),
                       ("Cache-Control", "s-maxage=2x"), ("Cache-Control", "s-maxage=1,s-maxage=2"),
                       ("X-Gallery-Expires", None), ("X-Gallery-Expires", "bad"),
                       ("X-Gallery-Expires", "1")):
        overrides = {key: value}
        with page.expect_response("**/api/works"):
            works_alert.get_by_text("再取得").click()
        expect(works_alert).to_be_visible()
    page.close()

    # A miss immediately after each successful save must show the new row.
    page = browser.new_page()
    page.route("**/*", route_request)
    saved = {works: [], notes: []}

    def miss(route):
        if route.request.method == "POST":
            return route_request(route)
        path = urlsplit(route.request.url).path
        route.fulfill(headers=cache_headers(time.time()), json=saved[path])

    page.route("**/api/**", miss)
    page.goto("http://localhost/")
    login("miss")
    for key, value in dict(title="例", source="HTTPS://EXAMPLE.ORG", code="// 例",
                           credit="作者", note="解説").items():
        field(key).fill(value)
    request = submit(page.get_by_text("公開する"))
    data = request.request.post_data_json
    assert data["source"] == "https://example.org/"
    saved[works].append(dict(data, id="1"))
    request.fulfill(status=201, json={})
    expect(page.get_by_role("status")).to_contain_text("投稿しました")
    page.reload()
    expect(page.get_by_role("heading", name="例", exact=True)).to_be_visible()
    page.get_by_text("コメントを見る").click()
    expect(page.get_by_text("まだコメントはありません。")).to_be_visible()
    login("miss")
    field("text").fill("感想")
    request = submit(page.get_by_text("コメントを投稿"))
    saved[notes].append(dict(request.request.post_data_json, id="2"))
    request.fulfill(status=201, json={})
    expect(page.get_by_role("status")).to_contain_text("投稿しました")
    page.reload()
    page.get_by_text("コメントを見る").click()
    expect(page.get_by_text("感想", exact=True)).to_be_visible()
    page.close()

    # Both lists read before save T. Keep the old responses in flight across T.
    for early in ("absolute", "relative"):
        page = browser.new_page()
        t = 1800000000
        page.clock.install(time=datetime.fromtimestamp(t - 10, timezone.utc))
        page.clock.pause_at(datetime.fromtimestamp(t - 3, timezone.utc))
        page.route("**/*", route_request)
        pending_reads = {}
        counts = {works: 0, notes: 0}

        def boundary(route):
            path = urlsplit(route.request.url).path
            counts[path] += 1
            if counts[path] == 2:
                pending_reads[path] = route
                return
            fresh = counts[path] > 2
            data = ([dict(work, title="新作" if fresh else "旧作")] if path == works
                    else [dict(id="2", text="新着感想" if fresh else "旧感想")])
            headers = cache_headers(t + 3520 if fresh else t - 3)
            if not fresh:
                headers["Age"] = "3539" if path == notes else "3538"
            route.fulfill(headers=headers, json=data)

        page.route("**/api/**", boundary)
        page.goto("http://localhost/")
        page.get_by_text("コメントを見る").evaluate("el => el.click()")
        expect(page.get_by_text("旧感想")).to_be_visible()
        # Start the second GETs just before T by advancing to their expiry.
        page.clock.fast_forward(1000)
        expect(page.get_by_text("旧感想")).to_be_hidden()
        page.clock.fast_forward(1000)
        deadline = time.monotonic() + 5
        while len(pending_reads) < 2:
            assert time.monotonic() < deadline
            page.wait_for_timeout(10)
        page.clock.fast_forward(11000)
        headers = cache_headers(t - 1, 3530)
        if early == "absolute":
            headers["X-Gallery-Expires"] = str(t + 3520)
        else:
            headers["Age"] = "9"
        pending_reads[works].fulfill(headers=headers, json=[dict(work, title="保存前")])
        if early == "relative":
            headers["Age"] = "8"
        pending_reads[notes].fulfill(headers=headers, json=[dict(id="1", text="保存前感想")])
        expect(page.get_by_text("保存前感想")).to_be_visible()
        page.clock.fast_forward(3509000)
        expect(page.get_by_text("保存前", exact=True)).to_be_visible()
        expect(page.get_by_text("保存前感想")).to_be_visible()
        page.clock.fast_forward(1000)
        for instant in (3520, 3599, 3600, 3601):
            if instant != 3520:
                page.clock.fast_forward(79000 if instant == 3599 else 1000)
            assert page.evaluate("Date.now()") == (t + instant) * 1000
            expect(page.get_by_text("新作", exact=True)).to_be_visible()
            expect(page.get_by_text("新着感想")).to_be_visible()
            expect(page.get_by_text("保存前")).to_have_count(0)
            assert counts == {works: 3, notes: 3}
        page.close()
    browser.close()
    print("Browser checks passed")
