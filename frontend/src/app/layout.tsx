import "./globals.css";
export const metadata = { title: "プログラ魅 ｜ OSS のコードギャラリー" };
export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="ja">
      <body>{children}</body>
    </html>
  );
}
