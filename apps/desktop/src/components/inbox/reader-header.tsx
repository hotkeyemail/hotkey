import type { ReactNode } from "react";

type ReaderHeaderProps = {
  subject: string;
  visible: boolean;
  logo?: ReactNode;
};

export function ReaderHeader({ subject, visible, logo }: ReaderHeaderProps) {
  return (
    <div
      className="reader-header"
      data-visible={visible}
      data-tauri-drag-region="deep"
      aria-hidden="true"
    >
      {logo}
      <p className="reader-header-title">{subject}</p>
    </div>
  );
}
