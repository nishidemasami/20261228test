import { useEffect, useRef, useState } from "react";

async function read<T>(url: string) {
  const start = Date.now();
  const response = await fetch(url, { cache: "no-store" });
  if (!response.ok) throw Error();
  const age = response.headers.get("Age");
  const date = Date.parse(response.headers.get("Date") ?? "");
  const origin = age === null && Number.isFinite(date)
    ? Math.min(start, date)
    : start;
  const items: T[] = await response.json();
  const expires = origin + (3600 - Number(age)) * 1000;
  if ((age !== null && !/^\d+$/.test(age)) || !Array.isArray(items) || expires <= Date.now())
    throw Error();
  return { items, expires };
}

// Each mounted list has a stable URL (comments are keyed by work ID).
export function useGallery<T>(url: string, active = true) {
  const [items, setItems] = useState<T[]>([]);
  const [state, setState] = useState<"loading" | "ready" | "failed">("loading");
  const [attempt, retry] = useState(0);
  const check = useRef<((recover?: boolean) => void) | null>(null);
  const enabled = useRef(false);

  useEffect(() => {
    let expires = 0;
    let pending = false;
    let disposed = false;
    let failed = false;
    let timer: number;
    let previousStart = -Infinity;

    function onResume() {
      void refresh();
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
        if (now - previousStart < 60000 && remaining < 60000)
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

  useEffect(() => {
    const wasActive = enabled.current;
    enabled.current = active;
    if (active) check.current?.(!wasActive);
  }, [active, attempt, url]);

  return { items, state, retry: () => retry((n) => n + 1) };
}
