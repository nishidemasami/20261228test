"use client";
import { useState, useRef, FormEvent } from "react";
import { useGallery } from "./useGallery";
import type { CognitoUserSession } from "amazon-cognito-identity-js";
import { GalleryField, validateField } from "./GalleryField";
import { Painting } from "./Painting";

type Work = {
  id: string;
  title: string;
  code: string;
  note: string;
  credit: string;
  theme: string;
  source: string;
};
const example: Work = {
  id: "",
  title: "波の織物",
  theme: "ink",
  credit: "プログラ魅 ｜ MIT",
  source:
    "https://github.com/nishidemasami/20261228test/blob/main/frontend/src/app/page.tsx",
  note: "一行ごとにずれる余弦の波。空白の幅だけで、織り目がゆっくりとほどけます。",
  code: `for (let y = 0; y < 24; y++) {
  const gap = 8 + 7 * Math.cos(y / 4)
  const thread = " ".repeat(gap) + "╱"
  console.log(thread.repeat(5))
}`,
};
const blank = { title: "", source: "", credit: "", note: "", code: "" };
const path = "/api/works";
function CommentForm({ url, pending, send }: {
  url: string;
  pending: string | null;
  send: (e: FormEvent<HTMLFormElement>, url: string) => void;
}) {
  const [text, setText] = useState("");
  return (
    <form onSubmit={(e) => send(e, url)} onReset={() => setText("")}>
      <GalleryField
        name="text"
        label="コメント"
        value={text}
        change={setText}
        disabled={pending === url}
      />
      <button disabled={!!pending}>コメントを投稿</button>
    </form>
  );
}

function Comments({
  url,
  visible,
  member,
  pending,
  send,
}: {
  url: string;
  visible: boolean;
  member: boolean;
  pending: string | null;
  send: (e: FormEvent<HTMLFormElement>, url: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const { items: notes, state, retry } = useGallery<{ id: string; text: string }>(
    url,
    visible && open,
  );
  return (
    <details onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary>コメントを見る</summary>
      {open && state === "ready" ? (
        notes.length ? (
          notes.map((n) => <p key={n.id}>{n.text}</p>)
        ) : (
          <p>まだコメントはありません。</p>
        )
      ) : state === "failed" ? (
        <p>読み込めませんでした。<button onClick={retry}>再取得</button></p>
      ) : (
        "読み込み中…"
      )}
      {member ? (
        <CommentForm url={url} pending={pending} send={send} />
      ) : (
        <p>コメントするにはログインしてください。</p>
      )}
    </details>
  );
}
export default function Home() {
  const { items: works, state, retry } = useGallery<Work>(path);
  const [session, login] = useState<CognitoUserSession | null>(null);
  const [mode, choose] = useState("ログイン");
  const [message, tell] = useState("");
  const [theme, paint] = useState("ink");
  const [draft, edit] = useState(blank);
  const [busy, wait] = useState(false);
  const [pending, setPending] = useState<string | null>(null);
  const activePost = useRef<AbortController | null>(null);

  function endSession(message: string) {
    activePost.current?.abort();
    activePost.current = null;
    setPending(null);
    login(null);
    edit(blank);
    paint("ink");
    tell(message);
    sessionStorage.clear();
  }

  async function auth(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = e.currentTarget;
    const data = new FormData(form);
    wait(true);
    try {
      const { authenticate } = await import("./auth");
      const result = await authenticate(
        mode,
        String(data.get("email")).trim(),
        String(data.get("password")),
        String(data.get("code")),
      );
      if (result) {
        login(result);
        tell("ログインしました");
      } else if (mode === "登録") {
        choose("確認");
        tell("メールの確認コードを入力してください。");
      } else {
        choose("ログイン");
        tell("登録完了。ログインしてください。");
      }
    } catch (err) {
      tell(err instanceof Error ? err.message : "認証できませんでした");
    } finally {
      wait(false);
    }
  }
  async function send(e: FormEvent<HTMLFormElement>, url: string) {
    e.preventDefault();
    if (activePost.current) return;
    if (!session?.isValid()) {
      endSession("再度ログインしてください");
      return;
    }
    const form = e.currentTarget;
    const data = new FormData(form);
    if (url === path) {
      for (const name of ["title", "source", "credit", "note", "code"] as const) {
        const checked = validateField(name, String(data.get(name) ?? ""));
        if (checked === null) return;
        data.set(name, checked);
      }
      if (!["ink", "paper", "forest"].includes(String(data.get("theme")))) return;
    } else if (validateField("text", String(data.get("text") ?? "")) === null) {
      return;
    }
    const body = JSON.stringify(Object.fromEntries(data));
    const request = new AbortController();
    activePost.current = request;
    setPending(url);
    tell("");
    try {
      const response = await fetch(url, {
        method: "POST",
        signal: request.signal,
        headers: {
          Authorization: "Bearer " + session.getAccessToken().getJwtToken(),
          "Content-Type": "application/json",
        },
        body,
      });
      if (request.signal.aborted) return;
      if (response.status === 401) {
        endSession("再度ログインしてください");
        return;
      }
      if (!response.ok) throw Error();
      form.reset();
      if (url === path) {
        edit(blank);
        paint("ink");
      }
      tell("投稿しました。一覧と表示中のコメントは最長1時間で自動再取得します。");
    } catch {
      if (request.signal.aborted) return;
      tell(
        "投稿できませんでした。入力内容を確認し、時間をおいて再度お試しください。",
      );
    } finally {
      if (activePost.current === request) {
        activePost.current = null;
        setPending(null);
      }
    }
  }
  return (
    <main>
      <header>
        <b>プログラ魅</b>
        {session ? (
          <button onClick={() => endSession("ログアウトしました")}>
            ログアウト
          </button>
        ) : (
          <details>
            <summary>ログイン・登録</summary>
            <form onSubmit={auth}>
              <select
                aria-label="操作"
                value={mode}
                onChange={(e) => choose(e.target.value)}
              >
                {["ログイン", "登録", "確認"].map((m) => (
                  <option key={m}>{m}</option>
                ))}
              </select>
              <input
                required
                name="email"
                type="email"
                placeholder="メールアドレス"
              />
              {mode === "確認" ? (
                <input
                  key="confirm"
                  name="code"
                  required
                  placeholder="確認コード"
                />
              ) : (
                <input
                  key="password"
                  name="password"
                  type="password"
                  required
                  placeholder="パスワード"
                />
              )}
              <button disabled={busy}>{mode}</button>
            </form>
          </details>
        )}
      </header>
      {message && (
        <aside role="status">
          {message}
          <button onClick={() => tell("")}>閉じる</button>
        </aside>
      )}
      <section>
        <small>OPEN SOURCE　/　CODE GALLERY</small>
        <h1>コードを、鑑賞する。</h1>
        <p>オープンソースの一節に宿る、美しい形と発想を集めました。</p>
      </section>
      {session && (
        <details>
          <summary>＋ 作品を投稿</summary>
          <form onSubmit={(e) => send(e, path)}>
            {([
              ["title", "作品名"],
              ["source", "出典 https://…"],
              ["credit", "作者と OSS ライセンス"],
              ["note", "鑑賞のポイント"],
              ["code", "掲載可能なコードと必要な権利表示"],
            ] as const).map(([name, label]) => (
              <GalleryField
                key={name}
                name={name}
                label={label}
                value={draft[name]}
                change={(value) => edit((old) => ({ ...old, [name]: value }))}
                disabled={pending === path}
              />
            ))}
            <label>
              ハイライト　
              <select
                disabled={pending === path}
                name="theme"
                value={theme}
                onChange={(e) => paint(e.target.value)}
              >
                <option value="ink">夜空</option>
                <option value="paper">和紙</option>
                <option value="forest">深緑</option>
              </select>
            </label>
            <Painting code={draft.code && draft.code.length <= 6000 ? draft.code : example.code} theme={theme} />
            <button disabled={!!pending}>公開する</button>
          </form>
        </details>
      )}
      {state === "failed" ? (
        <p role="alert">
          投稿を取得できません。常設作品を表示しています。
          <button onClick={retry}>再取得</button>
        </p>
      ) : state === "loading" ? (
        <p>作品を読み込み中…</p>
      ) : null}
      {/* Keep keyed forms mounted during refresh to preserve drafts and POSTs. */}
      {[...works, example].map((w) => (
        <article key={w.id} hidden={!!w.id && state !== "ready"}>
          <Painting {...w} />
          <div>
            <small>{w.id ? "COLLECTION" : "常設作品"}</small>
            <h2>{w.title}</h2>
            <p>{w.note}</p>
            <a href={w.source} target="_blank" rel="noreferrer">
              {w.credit} ↗
            </a>
            {w.id && (
              <Comments
                visible={state === "ready"}
                url={path + "/" + w.id + "/comments"}
                member={!!session}
                pending={pending}
                send={send}
              />
            )}
          </div>
        </article>
      ))}
    </main>
  );
}
