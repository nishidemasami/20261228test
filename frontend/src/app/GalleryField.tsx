import { useId } from "react";

const limits = { title: 80, credit: 200, source: 500, note: 800, code: 6000, text: 800 };
export type FieldName = keyof typeof limits;

export function normalizeSource(raw: string) {
  const value = raw.trim();
  if (/[\t\r\n]/.test(value)) return null;
  // URL() accepts shorthand and drops empty credentials. Check the authority first.
  const authority = /^https:\/\/([^/?#\\]+)/i.exec(value)?.[1];
  if (!authority || authority.includes("@")) return null;
  try {
    const url = new URL(value);
    if (!url.hostname || url.username || url.password || /[^\x21-\x7e]/.test(url.href))
      return null;
    return url.href;
  } catch {
    return null;
  }
}

export function validateField(name: FieldName, raw: string) {
  if (name === "source") {
    const normalized = normalizeSource(raw);
    return normalized !== null && normalized.length <= limits.source ? normalized : null;
  }
  return raw.trim() && raw.length <= limits[name] ? raw : null;
}

export function GalleryField({ name, label, value, change, disabled }: {
  name: FieldName;
  label: string;
  value: string;
  change: (value: string) => void;
  disabled: boolean;
}) {
  const hint = useId();
  const source = name === "source";
  const normalized = source ? normalizeSource(value) : value;
  const limit = limits[name];
  const left = limit - (normalized?.length ?? 0);
  const error = !value ? "" : !value.trim() ? "空白以外を入力してください"
    : normalized === null ? "ユーザー情報なしの https:// とホスト名が必要です"
    : left < 0 ? `${-left} 超過` : "";
  const Field = name === "code" || name === "note" || name === "text" ? "textarea" : "input";
  return (
    <>
      <Field
        name={name}
        placeholder={label}
        aria-label={label}
        aria-describedby={hint}
        aria-invalid={!!error}
        required
        disabled={disabled}
        rows={name === "code" ? 7 : undefined}
        inputMode={source ? "url" : undefined}
        value={value}
        onChange={(e) => change(e.target.value)}
        ref={(node: HTMLInputElement | HTMLTextAreaElement | null) => { node?.setCustomValidity(error); }}
      />
      <small id={hint}>
        {source ? "正規化後の ASCII 文字" : "UTF-16 単位（𠮷 は2）"}
        {" ・ "}上限 {limit} ・ {error || `残り ${left}`}
      </small>
    </>
  );
}
