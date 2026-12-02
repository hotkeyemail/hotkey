import type {
  AccountError,
  CommandError,
  ConfigFileError,
  DeveloperError,
  IntegrationError,
  PreferencesError,
  ShortcutStorageError,
} from "../tauri/generated/bindings";

const commandMessages = {
  invalidPage: "The requested page is invalid.",
  invalidSearch: "That search is too long. Shorten it and try again.",
  invalidReminder: "That reminder time is not valid.",
  invalidBatch: "Too many conversations are selected for one action. Select fewer and try again.",
  unknownAccount: "This account is unavailable.",
  readUnavailable: "This account does not support inbox reading.",
  messageNotFound: "This message is unavailable.",
  mailboxNotFound: "That mailbox no longer exists in this account.",
  operationUnavailable: "This mail change is no longer available.",
  operationInProgress: "Waiting for provider confirmation. Try again after it finishes.",
  organizeUnavailable: "This account does not support organizing messages.",
  invalidRecipients:
    "Check the recipients. Every address must be valid, and the message needs at least one.",
  sendUnavailable: "This account cannot send mail.",
  messageTooLarge: "This message is too large to send. Shorten it and try again.",
  providerUnreachable:
    "Gmail could not be reached, so nothing was changed. Check your connection and try again.",
  folderRejected:
    "That folder change was refused. Check its name, or whether its mail can be kept in Archive when deleting it.",
  sourceUnavailable: "The local mailbox is unavailable.",
  rawCopyUnavailable: "The original message is not stored on this device.",
  attachmentNotFound: "That attachment no longer exists.",
  attachmentTooLarge: "That attachment is too large.",
  attachmentUnavailable:
    "Gmail no longer has this message, so the attachment cannot be downloaded.",
  attachmentNotOpenable:
    "This kind of file can run programs, so Hotkey will not open it. Download it to review it yourself.",
  attachmentStorageUnavailable:
    "The attachment could not be stored on this device. Check that the disk has free space.",
} satisfies Record<CommandError["kind"], string>;

const shortcutMessages = {
  busy: "Shortcut storage is busy. Try again shortly.",
  unavailable: "Shortcut storage is unavailable. Your active shortcuts have not changed.",
  tooLarge: "Shortcut settings exceed the storage limit.",
  invalidConfig: "Shortcut settings are invalid or use an unsupported version.",
  fileInvalid: "The shortcuts file has an error, so nothing was saved. Fix the file and try again.",
  writeFailed: "Shortcut settings could not be saved. Your active shortcuts have not changed.",
  commitUncertain: "Storage could not confirm this save. Restart Hotkey before trying again.",
} satisfies Record<ShortcutStorageError["kind"], string>;

const preferenceMessages = {
  unavailable: "Preferences are unavailable. Your active preferences have not changed.",
  invalidPreferences: "Those preferences are not valid, so they were not saved.",
  fileInvalid: "The settings file has an error, so nothing was saved. Fix the file and try again.",
  accountUnavailable: "That account is no longer available.",
  writeFailed: "Preferences could not be saved. Your active preferences have not changed.",
  commitUncertain: "Storage could not confirm this save. Restart Hotkey before trying again.",
} satisfies Record<PreferencesError["kind"], string>;

const configFileMessages = {
  unavailable: "The file could not be reached. Nothing was changed.",
  tooLarge: "The file is too large to keep a copy of, so it was left as it is.",
  writeFailed: "The file could not be replaced. Nothing was changed.",
  commitUncertain: "Storage could not confirm this change. Restart Hotkey before trying again.",
} satisfies Record<ConfigFileError["kind"], string>;

const accountMessages = {
  accountNotFound: "This account is no longer available.",
  identityMismatch:
    "That Google account is not the one being reconnected. Sign in with the original account.",
  authorizationDenied:
    "Sign-in was declined, or Gmail access was not granted. Hotkey needs Gmail access to work with your mail. The account was not changed.",
  authorizationTimedOut: "Sign-in took too long and was stopped. Try again.",
  authorizationCancelled: "Sign-in was cancelled.",
  providerUnavailable:
    "Google sign-in is not set up. Set the Google client in your environment and restart Hotkey.",
  providerFailed: "The account provider could not be reached. Check your connection and retry.",
  credentialStoreUnavailable:
    "The system credential store is unavailable. Your saved sign-in could not be read or changed.",
  storageUnavailable: "Local account storage is unavailable. Nothing was changed.",
  nameInvalid: "Give the account a name of up to 40 characters, without line breaks.",
  nameTaken: "Another account already has that name. Choose a different one.",
  uncertainMessages: "This account cannot be removed while message delivery is uncertain.",
  orderInvalid: "The accounts changed while you were reordering them. Try again.",
} satisfies Record<AccountError["kind"], string>;

const developerMessages = {
  debugBuildRequired: "Developer tools require a debug build. Run the app with bun run dev.",
  exportFailed: "The export could not be saved to the Downloads folder.",
} satisfies Record<DeveloperError["kind"], string>;

const integrationMessages = {
  installedAppRequired:
    "Open an installed copy of Hotkey from Applications to register launch at login.",
  startupUnavailable: "The system's launch-at-login setting could not be read. Try again.",
  startupUpdateFailed:
    "Launch at login could not be changed. Check the current system setting before trying again.",
  startupUnconfirmed:
    "Hotkey could not confirm the launch-at-login change. Refresh the setting before trying again.",
  notificationSettingsUnavailable:
    "System notification settings could not be opened. Open them from your system settings.",
  testNotificationFailed:
    "The test alert could not be shown. Check that Hotkey is allowed to send notifications in your system settings.",
  alertLimitReached:
    "Hotkey is tracking as many alerts as it can this session. Restart Hotkey to send more.",
  linkNotOpenable: "Hotkey only opens web links from messages, so this link was not opened.",
  browserUnavailable: "The link could not be opened in your browser. Try again.",
} satisfies Record<IntegrationError["kind"], string>;

export function describeIntegrationError(error: IntegrationError): string {
  return integrationMessages[error.kind];
}

export function describeCommandError(error: CommandError): string {
  return commandMessages[error.kind];
}

export function describeShortcutError(error: ShortcutStorageError): string {
  return shortcutMessages[error.kind];
}

export function describePreferencesError(error: PreferencesError): string {
  return preferenceMessages[error.kind];
}

export function describeConfigFileError(error: ConfigFileError): string {
  return configFileMessages[error.kind];
}

export function describeAccountError(error: AccountError): string {
  return accountMessages[error.kind];
}

export function describeDeveloperError(error: DeveloperError): string {
  return developerMessages[error.kind];
}

/** Transport rejections may contain untrusted diagnostics; never display them. */
export function describeTransportError(): string {
  return "The desktop request failed. Retry to reconnect.";
}

const fallbackMessages = {
  ...configFileMessages,
  ...commandMessages,
  ...shortcutMessages,
  ...preferenceMessages,
  ...accountMessages,
  ...developerMessages,
  ...integrationMessages,
};

/** Route error values are unknown even when application results are generated. */
export function describeError(error: unknown): string {
  if (error instanceof DesktopRequestError) {
    return error.message;
  }
  if (error && typeof error === "object" && "kind" in error) {
    for (const [kind, message] of Object.entries(fallbackMessages)) {
      if (error.kind === kind) {
        return message;
      }
    }
  }
  return describeTransportError();
}

/** Carries only a sanitized presentation message, never raw IPC diagnostics. */
export class DesktopRequestError extends Error {
  /** Rust's typed failure kind (`sourceUnavailable`), for choosing a recovery; never displayed. */
  readonly kind: string | undefined;

  constructor(message: string, kind?: string) {
    super(message);
    this.kind = kind;
  }
}

/** The local mailbox of an account could not be opened, so none of its mail can be read. */
export function isMailboxUnavailable(error: unknown): boolean {
  return error instanceof DesktopRequestError && error.kind === "sourceUnavailable";
}

/**
 * The transport rejected before Rust returned a typed result. The command may
 * still have completed, so callers must reconcile with Rust rather than assume
 * nothing changed or repeat the command.
 */
export class DesktopTransportError extends DesktopRequestError {}
