import {
  ChevronRightIcon as ChevronRight,
  MailIcon as Mail,
  ShieldCheckIcon as ShieldCheck,
} from "@hotkey/ui/icons";

export function ConnectPreview() {
  return (
    <div className="connect-content">
      <div className="dialog-symbol">
        <Mail />
      </div>
      <h2>Your mail. Your space.</h2>
      <p className="muted">
        A preview of account setup. Provider connections are not available in this build.
      </p>
      {["Gmail", "IMAP / SMTP", "Outlook"].map((name, index) => (
        <div className="provider-choice" key={name}>
          <span className="provider-monogram">{name[0]}</span>
          <div>
            <strong>{name}</strong>
            <small>{index === 0 ? "First integration planned" : "Future provider adapter"}</small>
          </div>
          <span className="demo-pill">Coming soon</span>
          <ChevronRight size={14} />
        </div>
      ))}
      <div className="privacy-note">
        <ShieldCheck />
        <p>
          No Hotkey account. Connect directly to your email provider when integrations are ready.
        </p>
      </div>
    </div>
  );
}
