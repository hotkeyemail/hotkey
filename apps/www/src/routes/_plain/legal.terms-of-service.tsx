import { createFileRoute } from "@tanstack/react-router";
import { LegalPage, type LegalSection } from "../../components/legal-page";

export const Route = createFileRoute("/_plain/legal/terms-of-service")({
  head: () => ({ meta: [{ title: "Terms of Service · Hotkey" }] }),
  component: TermsOfService,
});

const sections: readonly LegalSection[] = [
  {
    heading: "Agreement",
    paragraphs: [
      "By using the Hotkey website, desktop application or optional services, you agree to these terms. If you do not agree, do not use them.",
    ],
  },
  {
    heading: "Pre-release software",
    paragraphs: [
      "Hotkey is under active development and may change, break or be withdrawn without notice. Do not rely on it as your only way to reach important mail.",
    ],
  },
  {
    heading: "License",
    paragraphs: [
      "The application source code is published in the Hotkey repository, and its use, modification and distribution are governed by the license published there. These terms do not grant additional rights to the code, and nothing here limits the rights that license gives you.",
    ],
  },
  {
    heading: "Your accounts and mail",
    paragraphs: [
      "You connect your own email accounts and remain responsible for them, for the mail you send and for following your provider's terms. Hotkey does not host your mail. You are responsible for keeping your device and credentials secure.",
    ],
  },
  {
    heading: "Acceptable use",
    paragraphs: [
      "Do not use Hotkey or its services to break the law, send spam or malicious content, or attack, overload or probe the services or anyone else's systems. Do not misuse the sender icon, update or relay services, including by automating requests beyond normal use of the application.",
    ],
  },
  {
    heading: "Third-party services",
    paragraphs: [
      "Hotkey works with services we do not control, such as your email provider. Their terms apply to your use of them, and we are not responsible for their availability or conduct.",
    ],
  },
  {
    heading: "No warranty",
    paragraphs: [
      "Hotkey and its services are provided as is and as available, without warranties of any kind, express or implied, including merchantability, fitness for a particular purpose and non-infringement. We do not promise that mail will be delivered, synchronized or recoverable, or that the software will be error free.",
    ],
  },
  {
    heading: "Limitation of liability",
    paragraphs: [
      "To the extent the law allows, the maintainers and contributors are not liable for indirect, incidental or consequential damages, or for lost mail, data, profits or business, arising from your use of Hotkey. Nothing in these terms limits liability that cannot be limited by law.",
    ],
  },
  {
    heading: "Changes and termination",
    paragraphs: [
      "We may change these terms, and we may change, suspend or end any service at any time. Continued use after a change means you accept the updated terms. You can stop using Hotkey at any time by uninstalling it.",
    ],
  },
  {
    heading: "Contact",
    paragraphs: ["Questions about these terms: support@hotkey.email."],
  },
];

function TermsOfService() {
  return <LegalPage title="Terms of Service" updated="2026-12-02" sections={sections} />;
}
