type ReaderHeaderProps = {
  subject: string;
  visible: boolean;
};

export function ReaderHeader({ subject, visible }: ReaderHeaderProps) {
  return (
    <div
      className="reader-header"
      data-visible={visible}
      data-tauri-drag-region="deep"
      aria-hidden="true"
    >
      <p className="reader-header-title">{subject}</p>
    </div>
  );
}
