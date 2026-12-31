import { useLayoutEffect, useRef, useState } from "react";

import { flushSync } from "react-dom";

function seconds(value: string | null) {
  if (!value || !/^\d+$/.test(value) || !Number.isSafeInteger(Number(value) * 1000))
    throw Error();
  return Number(value);
}

function deadline(headers: Headers, start: number) {
  const absolute = seconds(headers.get("X-Gallery-Expires")) * 1000;
  const directives = headers.get("Cache-Control")?.split(",")
    .filter((part) => /^\s*s-maxage\b/i.test(part));
  if (directives?.length !== 1) throw Error();
  const ttl = seconds(/^\s*s-maxage\s*=\s*(\d+)\s*$/i.exec(directives[0])?.[1] ?? null);
  if (ttl < 1 || ttl > 3540) throw Error();

  const age = headers.get("Age");
  if (age !== null)
    return Math.min(absolute, start + (ttl - seconds(age)) * 1000);

  const date = headers.get("Date");
  if (!date || new Date(date).toUTCString() !== date || !Number.isFinite(Date.parse(date)))
    throw Error();
  return Math.min(absolute, Math.min(start, Date.parse(date)) + ttl * 1000);
}

async function read<T>(url: string) {
  const start = Date.now();
  const response = await fetch(url, { cache: "no-store" });
  if (!response.ok) throw Error();
  const expires = deadline(response.headers, start);
  const items: T[] = await response.json();
  if (!Array.isArray(items) || expires <= Date.now()) throw Error();
  return { items, expires };
}

// Each mounted list has a stable URL (comments are keyed by work ID).
export function useGallery<T>(url: string, active = true) {
  const [items, setItems] = useState<T[]>([]);
  const [state, setState] = useState<"loading" | "ready" | "failed">("loading");
  const [attempt, retry] = useState(0);
  const check = useRef<((recover?: boolean) => void) | null>(null);
  const enabled = useRef(false);

  useLayoutEffect(() => {
    let expires = 0;
    let pending = false;
    let disposed = false;
    let failed = false;
    let timer: number;
    let previousStart = -Infinity;

    function onResume() {
      flushSync(() => { void refresh(); });
    }

    function subscribe() {
      document.addEventListener("visibilitychange", onResume);
      window.addEventListener("pageshow", onResume);
    }

    function unsubscribe() {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", onResume);
      window.removeEventListener("pageshow", onResume);
    }

    async function refresh(recover = false) {
      if (disposed || pending) return;
      if (failed) {
        if (!recover) return;
        failed = false;
        previousStart = -Infinity;
        subscribe();
      }
      clearTimeout(timer);
      const now = Date.now();
      if (expires > now) {
        timer = window.setTimeout(onResume, expires - now);
        return;
      }
      setState("loading");
      if (!enabled.current || document.hidden) return;
      pending = true;
      try {
        const result = await read<T>(url);
        if (disposed) return;
        const remaining = result.expires - Date.now();
        // Stop a cache repeatedly returning almost-expired responses.
        if (remaining <= 0 || (now - previousStart < 60000 && remaining < 60000))
          throw Error();
        previousStart = now;
        expires = result.expires;
        setItems(result.items);
        setState("ready");
        timer = window.setTimeout(onResume, Math.max(0, remaining));
      } catch {
        if (!disposed) {
          failed = true;
          setState("failed");
          unsubscribe();
        }
      } finally {
        pending = false;
      }
    }

    check.current = refresh;
    subscribe();
    return () => {
      disposed = true;
      check.current = null;
      unsubscribe();
    };
  }, [url, attempt]);

  useLayoutEffect(() => {
    const wasActive = enabled.current;
    enabled.current = active;
    if (active) check.current?.(!wasActive);
  }, [active, attempt, url]);

  return { items, state, retry: () => retry((n) => n + 1) };
}
