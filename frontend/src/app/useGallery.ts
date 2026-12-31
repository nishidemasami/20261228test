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
  const check = useRef<(() => void) | null>(null);
  const enabled = useRef(false);

  useEffect(() => {
    let expires = 0;
    let pending = false;
    let disposed = false;
    let timer: number;
    let previousStart = -Infinity;

    async function refresh() {
      if (disposed || pending) return;
      clearTimeout(timer);
      const now = Date.now();
      if (expires > now) {
        timer = window.setTimeout(refresh, expires - now);
        return;
      }
      setState("loading");
      if (!enabled.current || document.hidden) return;
      pending = true;
      try {
        const result = await read<T>(url);
        if (disposed) return;
        // Stop a cache repeatedly returning almost-expired responses.
        if (now - previousStart < 60000 && result.expires - now < 60000)
          throw Error();
        previousStart = now;
        expires = result.expires;
        setItems(result.items);
        setState("ready");
        timer = window.setTimeout(refresh, expires - Date.now());
      } catch {
        if (!disposed) {
          setState("failed");
          unsubscribe();
        }
      } finally {
        pending = false;
      }
    }

    function unsubscribe() {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", refresh);
      window.removeEventListener("pageshow", refresh);
      check.current = null;
    }
    check.current = refresh;
    document.addEventListener("visibilitychange", refresh);
    window.addEventListener("pageshow", refresh);
    return () => {
      disposed = true;
      unsubscribe();
    };
  }, [url, attempt]);

  useEffect(() => {
    enabled.current = active;
    if (active) check.current?.();
  }, [active, attempt, url]);

  return { items, state, retry: () => retry((n) => n + 1) };
}
