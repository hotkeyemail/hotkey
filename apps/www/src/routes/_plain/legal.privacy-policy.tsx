import { createFileRoute } from "@tanstack/react-router";
import { LegalPage, type LegalSection } from "../../components/legal-page";

export const Route = createFileRoute("/_plain/legal/privacy-policy")({
  head: () => ({ meta: [{ title: "Privacy Policy · Hotkey" }] }),
  component: PrivacyPolicy,
});

const sections: readonly LegalSection[] = [
  {
    heading: "Scope",
    paragraphs: [
      "This policy covers the Hotkey website, the Hotkey desktop application and the optional Hotkey services the application can contact: the sender icon service, the update service and the Gmail notification relay.",
    ],
  },
  {
    heading: "Your mail stays with you",
    paragraphs: [
      "Hotkey connects directly to your email provider. There is no Hotkey account, and we do not operate mail servers, receive your messages or store your mail. Downloaded mail, drafts and search indexes live on your device.",
      "Account credentials are kept in your operating system's credential store. They are never sent to Hotkey.",
    ],
  },
  {
    heading: "The website",
    paragraphs: [
      "The website sets no cookies, runs no analytics and has no accounts. Our hosting provider may process standard request data, such as your IP address and the pages requested, to deliver the site and keep it secure.",
    ],
  },
  {
    heading: "Optional services",
    paragraphs: [
      "Sender icons: to show a logo next to a sender, the application can ask the sender icon service for the sender's domain. Only the domain and a Hotkey user agent with the application version are sent, never the address, the message or who you are. The service keeps no database and does not persist what it is asked. You can turn this off in Privacy settings.",
      "Updates: checking for updates sends the update channel, the installed version, the operating system and the architecture. No installation identifier, account or mail information is sent. The connection still reveals your IP address to the update host, and access logging is disabled.",
      "Gmail relay: if you enable timely Gmail notifications, the relay forwards change hints to your device. It never fetches mail or holds Gmail tokens, and it must not log addresses, tokens, subjects or message content. The operator can still observe that a mailbox had activity and when.",
    ],
  },
  {
    heading: "Telemetry",
    paragraphs: [
      "Telemetry is off by default and sent only if you opt in. No third-party analytics service is needed to run Hotkey.",
    ],
  },
  {
    heading: "Message content",
    paragraphs: [
      "Hotkey disables scripting in email and renders messages in an isolated frame. Remote images and styles load by default, and you can turn either off in Privacy & Security. Loading remote content sends a request to the sender's server, which can reveal that a message was opened and your IP address.",
      "Optional AI features run on your device with models you choose. Core email features work with them disabled.",
    ],
  },
  {
    heading: "Your email provider and other third parties",
    paragraphs: [
      "Your provider, such as Google, processes your mail under its own terms and privacy policy. Signing in with Google is handled by Google. Hotkey is not responsible for how your provider or a sender handles your data.",
    ],
  },
  {
    heading: "Retention and your choices",
    paragraphs: [
      "Because your data lives on your device, you control it. Removing an account in Hotkey deletes that account's local mail. Uninstalling the application does not delete your local data by default: mail and other application data stay in the application's data folder, and settings and shortcuts stay in its configuration folder, which may be part of your dotfiles repository. To remove everything, delete those folders yourself after uninstalling. We hold no copy of your data to delete on request.",
      "For requests about data you believe we hold, write to the address below.",
    ],
  },
  {
    heading: "Children",
    paragraphs: ["Hotkey is not directed at children, and we do not knowingly collect their data."],
  },
  {
    heading: "Changes",
    paragraphs: [
      "We will update this page and its date when this policy changes. Material changes to what the services collect will also be noted in the release notes.",
    ],
  },
  {
    heading: "Contact",
    paragraphs: ["Questions about privacy: support@hotkey.email."],
  },
];

function PrivacyPolicy() {
  return <LegalPage title="Privacy Policy" updated="2026-12-02" sections={sections} />;
}
