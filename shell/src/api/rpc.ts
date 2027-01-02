// The JSON-RPC 2.0 messages of the WebSocket, typed from the Rust types (bindings/, by ts-rs): the
// methods, the error codes and the request; what arrives is read in incomingWire.ts.

// From the leaf bootNative.ts, not guard.ts: the push worker (src/push/sw.ts) bundles this module
// and must not pull in the app's launch seam nor the press recorder that guard.ts evaluates.
import { nativeStringify } from "./bootNative";
import type { ActivityListParams } from "@bindings/ActivityListParams";
import type { ActivityListResult } from "@bindings/ActivityListResult";
import type { ActivityUsageParams } from "@bindings/ActivityUsageParams";
import type { ActivityUsageResult } from "@bindings/ActivityUsageResult";
import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { AttachmentAddFileParams } from "@bindings/AttachmentAddFileParams";
import type { AttachmentAddFilePartParams } from "@bindings/AttachmentAddFilePartParams";
import type { AttachmentAddFileResult } from "@bindings/AttachmentAddFileResult";
import type { AttachmentAddParams } from "@bindings/AttachmentAddParams";
import type { AttachmentAddResult } from "@bindings/AttachmentAddResult";
import type { AttachmentGetFileParams } from "@bindings/AttachmentGetFileParams";
import type { AttachmentGetFileResult } from "@bindings/AttachmentGetFileResult";
import type { AttachmentGetParams } from "@bindings/AttachmentGetParams";
import type { AttachmentGetResult } from "@bindings/AttachmentGetResult";
import type { AttachmentRemoveParams } from "@bindings/AttachmentRemoveParams";
import type { CardAnswerParams } from "@bindings/CardAnswerParams";
import type { CardAnswerResult } from "@bindings/CardAnswerResult";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ConversationChoicesParams } from "@bindings/ConversationChoicesParams";
import type { ConversationChooseParams } from "@bindings/ConversationChooseParams";
import type { ConversationChooseResult } from "@bindings/ConversationChooseResult";
import type { ConversationCreateParams } from "@bindings/ConversationCreateParams";
import type { ConversationCreateResult } from "@bindings/ConversationCreateResult";
import type { ConversationDeleteResult } from "@bindings/ConversationDeleteResult";
import type { ConversationExportResult } from "@bindings/ConversationExportResult";
import type { ConversationIdParams } from "@bindings/ConversationIdParams";
import type { ConversationMoveParams } from "@bindings/ConversationMoveParams";
import type { ConversationMoveResult } from "@bindings/ConversationMoveResult";
import type { ConversationOutputParams } from "@bindings/ConversationOutputParams";
import type { ConversationPromptTextParams } from "@bindings/ConversationPromptTextParams";
import type { ConversationPromptTextResult } from "@bindings/ConversationPromptTextResult";
import type { ConversationRenameParams } from "@bindings/ConversationRenameParams";
import type { ConversationRenameResult } from "@bindings/ConversationRenameResult";
import type { ConversationRestoreResult } from "@bindings/ConversationRestoreResult";
import type { ConversationResumeParams } from "@bindings/ConversationResumeParams";
import type { ConversationResumeResult } from "@bindings/ConversationResumeResult";
import type { ConversationSearchAnswer } from "@bindings/ConversationSearchAnswer";
import type { ConversationSearchParams } from "@bindings/ConversationSearchParams";
import type { ConversationEndParams } from "@bindings/ConversationEndParams";
import type { ConversationEndPlanParams } from "@bindings/ConversationEndPlanParams";
import type { ConversationEndPlanResult } from "@bindings/ConversationEndPlanResult";
import type { ConversationEndResult } from "@bindings/ConversationEndResult";
import type { ConversationSetStateParams } from "@bindings/ConversationSetStateParams";
import type { ConversationSetStateResult } from "@bindings/ConversationSetStateResult";
import type { ConversationCompactParams } from "@bindings/ConversationCompactParams";
import type { ConversationCompactResult } from "@bindings/ConversationCompactResult";
import type { ConversationSetToolsParams } from "@bindings/ConversationSetToolsParams";
import type { ConversationTools } from "@bindings/ConversationTools";
import type { ConversationToolsParams } from "@bindings/ConversationToolsParams";
import type { OutputPage } from "@bindings/OutputPage";
import type { PluginSourcePlanParams } from "@bindings/PluginSourcePlanParams";
import type { PluginSourcePlanResult } from "@bindings/PluginSourcePlanResult";
import type { ProvidersSetDefaultParams } from "@bindings/ProvidersSetDefaultParams";
import type { ProvidersSetTierParams } from "@bindings/ProvidersSetTierParams";
import type { TiersView } from "@bindings/TiersView";
import type { ProvidersView } from "@bindings/ProvidersView";
import type { ConversationSendParams } from "@bindings/ConversationSendParams";
import type { ConversationSendResult } from "@bindings/ConversationSendResult";
import type { ConversationSendQueuedParams } from "@bindings/ConversationSendQueuedParams";
import type { ConversationUnqueueParams } from "@bindings/ConversationUnqueueParams";
import type { ConversationStopParams } from "@bindings/ConversationStopParams";
import type { ConversationStopResult } from "@bindings/ConversationStopResult";
import type { FileUpload } from "@bindings/FileUpload";
import type { FsListParams } from "@bindings/FsListParams";
import type { FsListResult } from "@bindings/FsListResult";
import type { FsStatParams } from "@bindings/FsStatParams";
import type { FsStatResult } from "@bindings/FsStatResult";
import type { HelloParams } from "@bindings/HelloParams";
import type { HelloResult } from "@bindings/HelloResult";
import type { KeysListResult } from "@bindings/KeysListResult";
import type { KeysResetParams } from "@bindings/KeysResetParams";
import type { KeysSetParams } from "@bindings/KeysSetParams";
import type { LinkResolveParams } from "@bindings/LinkResolveParams";
import type { LinkResolveResult } from "@bindings/LinkResolveResult";
import type { NotificationsListParams } from "@bindings/NotificationsListParams";
import type { NotificationsDismissedParams } from "@bindings/NotificationsDismissedParams";
import type { NotificationsDismissParams } from "@bindings/NotificationsDismissParams";
import type { NotificationsListResult } from "@bindings/NotificationsListResult";
import type { NotificationsMarkAllReadParams } from "@bindings/NotificationsMarkAllReadParams";
import type { NotificationsMarkReadParams } from "@bindings/NotificationsMarkReadParams";
import type { NotificationsReadParams } from "@bindings/NotificationsReadParams";
import type { PluginAddParams } from "@bindings/PluginAddParams";
import type { PluginAddPlanParams } from "@bindings/PluginAddPlanParams";
import type { PluginAddPlanResult } from "@bindings/PluginAddPlanResult";
import type { PluginAddResult } from "@bindings/PluginAddResult";
import type { PluginAssetParams } from "@bindings/PluginAssetParams";
import type { PluginAssetResult } from "@bindings/PluginAssetResult";
import type { PluginCallParams } from "@bindings/PluginCallParams";
import type { PluginCallResult } from "@bindings/PluginCallResult";
import type { PluginDetailsParams } from "@bindings/PluginDetailsParams";
import type { PluginDismissNewParams } from "@bindings/PluginDismissNewParams";
import type { PluginGrantNewParams } from "@bindings/PluginGrantNewParams";
import type { PluginUngrantedParams } from "@bindings/PluginUngrantedParams";
import type { PluginUngrantedResult } from "@bindings/PluginUngrantedResult";
import type { PluginInstallParams } from "@bindings/PluginInstallParams";
import type { PluginInstallPlanParams } from "@bindings/PluginInstallPlanParams";
import type { PluginInstallPlanResult } from "@bindings/PluginInstallPlanResult";
import type { PluginInstallResult } from "@bindings/PluginInstallResult";
import type { PluginUndoInstallParams } from "@bindings/PluginUndoInstallParams";
import type { PluginUninstallParams } from "@bindings/PluginUninstallParams";
import type { PluginUninstallResult } from "@bindings/PluginUninstallResult";
import type { PluginDetailsResult } from "@bindings/PluginDetailsResult";
import type { PluginDetectProgramsParams } from "@bindings/PluginDetectProgramsParams";
import type { PluginDetectProgramsResult } from "@bindings/PluginDetectProgramsResult";
import type { PluginListParams } from "@bindings/PluginListParams";
import type { PluginRefreshStatusParams } from "@bindings/PluginRefreshStatusParams";
import type { PluginRefreshStatusResult } from "@bindings/PluginRefreshStatusResult";
import type { PluginRemoveParams } from "@bindings/PluginRemoveParams";
import type { PluginRevokeParams } from "@bindings/PluginRevokeParams";
import type { PluginRevokeResult } from "@bindings/PluginRevokeResult";
import type { PluginRunCommandParams } from "@bindings/PluginRunCommandParams";
import type { PluginRunMenuItemParams } from "@bindings/PluginRunMenuItemParams";
import type { PluginRunResult } from "@bindings/PluginRunResult";
import type { PluginSearchParams } from "@bindings/PluginSearchParams";
import type { PluginSettingsApproveParams } from "@bindings/PluginSettingsApproveParams";
import type { PluginSettingsParams } from "@bindings/PluginSettingsParams";
import type { PluginSettingsResetParams } from "@bindings/PluginSettingsResetParams";
import type { PluginSettingsSetParams } from "@bindings/PluginSettingsSetParams";
import type { PluginStateGetParams } from "@bindings/PluginStateGetParams";
import type { PluginStateGetResult } from "@bindings/PluginStateGetResult";
import type { PluginStateSetParams } from "@bindings/PluginStateSetParams";
import type { PluginReloadParams } from "@bindings/PluginReloadParams";
import type { PluginReloadResult } from "@bindings/PluginReloadResult";
import type { PluginRestartParams } from "@bindings/PluginRestartParams";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { PluginViewParams } from "@bindings/PluginViewParams";
import type { PluginViewResult } from "@bindings/PluginViewResult";
import type { PluginViewOpenParams } from "@bindings/PluginViewOpenParams";
import type { FsUnwatchParams } from "@bindings/FsUnwatchParams";
import type { FsWatchParams } from "@bindings/FsWatchParams";
import type { PluginRevealParams } from "@bindings/PluginRevealParams";
import type { PhonePairing } from "@bindings/PhonePairing";
import type { PhoneParams } from "@bindings/PhoneParams";
import type { PluginRevealResult } from "@bindings/PluginRevealResult";
import type { PluginSecrets } from "@bindings/PluginSecrets";
import type { SecretStoreStatus } from "@bindings/SecretStoreStatus";
import type { SecretsClearParams } from "@bindings/SecretsClearParams";
import type { SecretsListParams } from "@bindings/SecretsListParams";
import type { SecretsRevealParams } from "@bindings/SecretsRevealParams";
import type { SecretsRevealResult } from "@bindings/SecretsRevealResult";
import type { SecretsRevealSettingParams } from "@bindings/SecretsRevealSettingParams";
import type { SecretsSetParams } from "@bindings/SecretsSetParams";
import type { SecretsSetPasswordParams } from "@bindings/SecretsSetPasswordParams";
import type { SecretsUnlockParams } from "@bindings/SecretsUnlockParams";
import type { SecretsUseVaultParams } from "@bindings/SecretsUseVaultParams";
import type { RpcError } from "@bindings/RpcError";
import type { SettingsPage } from "@bindings/SettingsPage";
import type { SettingsAgentsParams } from "@bindings/SettingsAgentsParams";
import type { SettingsAgentsResult } from "@bindings/SettingsAgentsResult";
import type { SettingsAgentFileParams } from "@bindings/SettingsAgentFileParams";
import type { SettingsAgentFileResult } from "@bindings/SettingsAgentFileResult";
import type { SettingsSetAgentDefaultParams } from "@bindings/SettingsSetAgentDefaultParams";
import type { SettingsGeneralAgentDefaultParams } from "@bindings/SettingsGeneralAgentDefaultParams";
import type { SettingsSetGeneralAgentDefaultParams } from "@bindings/SettingsSetGeneralAgentDefaultParams";
import type { GeneralAgentDefaultView } from "@bindings/GeneralAgentDefaultView";
import type { SettingsSetParams } from "@bindings/SettingsSetParams";
import type { SubResult } from "@bindings/SubResult";
import type { TopicParams } from "@bindings/TopicParams";
import type { WorkspaceCreateParams } from "@bindings/WorkspaceCreateParams";
import type { WorkspaceDeleteParams } from "@bindings/WorkspaceDeleteParams";
import type { WorkspaceListResult } from "@bindings/WorkspaceListResult";
import type { WorkspaceRenameParams } from "@bindings/WorkspaceRenameParams";
import type { WorkspaceResult } from "@bindings/WorkspaceResult";
import type { ExperimentalMethods } from "./experimentalWire";
import type { PreparedMethods } from "./preparedWire";
import type { GeneralMethods } from "./generalWire";
import type { AutomationMethods } from "./automationWire";
import type { PtyMethods } from "./ptyWire";
import type { ScreencastMethods } from "./screencastWire";
import type { SourceMethods } from "./sourcesWire";
import type { LearnMethods } from "./learnWire";
import type { LevelMethods } from "./levelWire";
import type { McpMethods } from "./mcpWire";
import type { AccountsMethods } from "./accountsWire";
import type { WindowConsoleMethods } from "./windowConsoleWire";
import type { PluginAsksMethods } from "./pluginAsksWire";
import type { ReviewMethods } from "./reviewWire";
import type { BackgroundMethods } from "./backgroundWire";
import type { PushMethods } from "./pushWire";
/** The API version this shell speaks, sent in `hello`. */
export const API_VERSION = 1;

/** Error codes of papote-server (`rpc::codes`), beside JSON-RPC's own. */
export const codes = {
  parse: -32700,
  invalidRequest: -32600,
  methodNotFound: -32601,
  invalidParams: -32602,
  internal: -32603,
  notFound: -32001,
  conflict: -32002,
  busy: -32003,
  hello: -32004,
  /** A plugin is not running and could not be started (`PluginUnavailableData`). */
  pluginUnavailable: -32005,
  /** A plugin handler answered an error (`PluginErrorData`). */
  pluginError: -32006,
  /** The file system refused a path of `fs.list` or `fs.stat` (`FsErrorData`). */
  fsRefused: -32007,
  /** An experimental feature is off (`FeatureDisabledData`, experimentalWire.ts). */
  featureDisabled: -32008,
  /** Not the server's: the socket closed before the answer came. */
  disconnected: -1,
  /** Not the server's: no answer came in the time the caller gave (`request`'s `timeoutMs`, `hello`). */
  timeout: -2,
  /**
   * Not the server's: a request that answers for the person or widens approval, not sent because
   * no press of theirs came first while plugin code runs in the window (approvalSends.ts).
   */
  noPress: -3,
} as const;

/** Every method: its params and its result (the plugin sources' in sourcesWire.ts). */
export interface Methods extends SourceMethods, ExperimentalMethods, GeneralMethods, AutomationMethods, PreparedMethods, ScreencastMethods, PtyMethods, LearnMethods, LevelMethods, McpMethods, AccountsMethods, WindowConsoleMethods, PluginAsksMethods, ReviewMethods, BackgroundMethods, PushMethods {
  hello: { params: HelloParams; result: HelloResult };
  sub: { params: TopicParams; result: SubResult };
  unsub: { params: TopicParams; result: unknown };
  "workspace.list": { params: Record<string, never>; result: WorkspaceListResult };
  /** A new workspace; its slug is derived from the name. `-32602` for an empty name or a bad folder. */
  "workspace.create": { params: WorkspaceCreateParams; result: WorkspaceResult };
  /** Its name only; the slug stays. `-32602` for an empty name, `-32001` for an unknown workspace. */
  "workspace.rename": { params: WorkspaceRenameParams; result: WorkspaceResult };
  /** Answers `{}`; `-32002` (WorkspaceDeleteRefusalData) while a conversation of it runs, `-32003` while a plugin change runs. */
  "workspace.delete": { params: WorkspaceDeleteParams; result: unknown };
  "conversation.create": { params: ConversationCreateParams; result: ConversationCreateResult };
  /** `{ turn }` on the person's turn; `{ queued }` (the message's id, already patched in) while a turn runs or waits on a card. */
  "conversation.send": { params: ConversationSendParams; result: ConversationSendResult };
  /** Takes back a queued message (patched `null`, its images unsent again); `-32002` once read or handed to the agent. Answers `null`. */
  "conversation.unqueue": { params: ConversationUnqueueParams; result: unknown };
  /** On the person's turn, a turn from the queued messages left; `-32002` when none is or a turn runs. */
  "conversation.sendQueued": { params: ConversationSendQueuedParams; result: ConversationSendResult };
  "conversation.stop": { params: ConversationStopParams; result: ConversationStopResult };
  /** One image for the next message, base64; `-32602` for a refused type, size, pixels or header. */
  "attachment.add": { params: AttachmentAddParams; result: AttachmentAddResult };
  /** A file of any type for the next message: its name made safe and unique (the result's), its bytes sent next; `-32602` over 50 MB or without a folder. */
  "attachment.addFile": { params: AttachmentAddFileParams; result: AttachmentAddFileResult };
  /** The next part of a file begun by `addFile`, at offset `received`; at most 4 MiB decoded. */
  "attachment.addFilePart": { params: AttachmentAddFilePartParams; result: FileUpload };
  /** An image or a file not yet sent; answers `{}`, `-32002` once it is sent. */
  "attachment.remove": { params: AttachmentRemoveParams; result: unknown };
  /** An image's bytes, base64, shown as a `data:` URL (the page's policy allows no `blob:`). */
  "attachment.get": { params: AttachmentGetParams; result: AttachmentGetResult };
  /** A slice (at most 4 MiB, base64) of a file a `file` card shows that is no image; ask again from the next offset until `complete`. */
  "attachment.getFile": { params: AttachmentGetFileParams; result: AttachmentGetFileResult };
  /** Into a workspace, from outside any: one way only, on the person's turn. */
  "conversation.move": { params: ConversationMoveParams; result: ConversationMoveResult };
  /** Mark done, End or Reopen: `-32002` while `working` or `needs-you`, and from `ended` to `done`. */
  "conversation.setState": { params: ConversationSetStateParams; result: ConversationSetStateResult };
  /** Answers an `interrupted` conversation's turn-failed card with Resume; `-32002` when it is not interrupted. */
  "conversation.resume": { params: ConversationResumeParams; result: ConversationResumeResult };
  /** What ending with an end action of its folder's filler would do (or, with `card`, the card's); changes nothing. `-32602` for an action the filler does not declare. */
  "conversation.endPlan": { params: ConversationEndPlanParams; result: ConversationEndPlanResult };
  /** Ends it with that action; `-32002` with `EndRefusal` as `data` when the plugin refused, the conversation unchanged. With `card`, answers that pending card. */
  "conversation.end": { params: ConversationEndParams; result: ConversationEndResult };
  /** A new title (trimmed, 1 to 60 characters, one line): `-32602` for a refused one, `-32002` while `working` or `needs-you`. */
  "conversation.rename": { params: ConversationRenameParams; result: ConversationRenameResult };
  "conversation.compact": { params: ConversationCompactParams; result: ConversationCompactResult };
  /** The exact text behind a fingerprint of a reply's instructions (`Message.promptSources`); `text` null when it is not stored (an older reply). `-32602` for a malformed fingerprint. */
  "conversation.promptText": { params: ConversationPromptTextParams; result: ConversationPromptTextResult };
  /** A card in plain words, by a hidden model call (`card` is its Markdown, at most 16000 characters); `-32602` for bad params. No generated binding yet. */
  "card.explain": { params: { conversation: string; card: string }; result: { text: string } };
  /** The tools a conversation has and those of its workspace it lacks (wiki: Conversations and agents › Tools of a conversation). */
  "conversation.tools": { params: ConversationToolsParams; result: ConversationTools };
  /** The person adds or removes tools, for the conversation or also in its agent's file (`file`); `-32602` refused, `-32001` unknown, `-32002` ended. */
  "conversation.setTools": { params: ConversationSetToolsParams; result: ConversationTools };
  /** Hides it at once (its header `set` to `null`); `conversation.restore` brings it back within `undoMs`. */
  "conversation.delete": { params: ConversationIdParams; result: ConversationDeleteResult };
  "conversation.restore": { params: ConversationIdParams; result: ConversationRestoreResult };
  "conversation.export": { params: ConversationIdParams; result: ConversationExportResult };
  /** The header search's conversations, by title and by message text, best first; `total` counts them all. */
  "conversation.search": { params: ConversationSearchParams; result: ConversationSearchAnswer };
  /** What the agent chip offers: the agents (a workspace's loaded ones, given it; else the Assistant), the configured providers (the default first) and their models. */
  "conversation.choices": { params: ConversationChoicesParams; result: ChoiceOptions };
  /**
   * Changes a conversation's agent, provider, model, effort or approval level. A running turn takes
   * the level from its next action, a model or effort from its next model call on Papote's own
   * loop; `nextTurn` answers the fields it keeps until the next turn.
   */
  "conversation.choose": { params: ConversationChooseParams; result: ConversationChooseResult };
  /** Settings › Providers & models: the last detection's rows, the default first. Runs nothing. */
  "providers.list": { params: Record<string, never>; result: ProvidersView };
  /** Runs the checks again and replaces the engine's providers; a Detect already running is joined. */
  "providers.detect": { params: Record<string, never>; result: ProvidersView };
  /** Saves the default for new conversations, or clears it (`null`: automatic); `-32602` unknown, unavailable or forced. */
  "providers.setDefault": { params: ProvidersSetDefaultParams; result: ProvidersView };
  /** Settings › Providers & models › Tiers: each offered provider's three tiers and the model each runs. Runs nothing. */
  "providers.tiers": { params: Record<string, never>; result: TiersView };
  /** Maps one tier of a provider to one of its models, or (`null`) back to Papote's default; `-32602` for a provider not offered or a model it does not offer. */
  "providers.setTier": { params: ProvidersSetTierParams; result: TiersView };
  "card.answer": { params: CardAnswerParams; result: CardAnswerResult };
  "settings.set": { params: SettingsSetParams; result: unknown };
  /** A workspace's Activity log from the store, newest first: pages past the topic's window with `before`. */
  "activity.list": { params: ActivityListParams; result: ActivityListResult };
  /** Settings › Agents for a workspace: each agent's default there and what it resolves to now. */
  "settings.agents": { params: SettingsAgentsParams; result: SettingsAgentsResult };
  /** The workspace file to open for an agent: its own, or its override (`.papote/agents/overrides/<name>.md`), written from the original when missing. */
  "settings.agentFile": { params: SettingsAgentFileParams; result: SettingsAgentFileResult };
  /** Sets or clears (`null`, `{}`) one agent's default in a workspace; answers its row. */
  "settings.setAgentDefault": { params: SettingsSetAgentDefaultParams; result: AgentDefaultView };
  "settings.generalAgentDefault": { params: SettingsGeneralAgentDefaultParams; result: GeneralAgentDefaultView };
  "settings.setGeneralAgentDefault": { params: SettingsSetGeneralAgentDefaultParams; result: GeneralAgentDefaultView };
  "plugin.call": { params: PluginCallParams; result: PluginCallResult };
  /** Runs a `shell.command`'s handler; `route`, when it answered one, is the address to follow. */
  "plugin.runCommand": { params: PluginRunCommandParams; result: PluginRunResult };
  /** Runs a `shell.menu` item's handler; answers as `plugin.runCommand`. */
  "plugin.runMenuItem": { params: PluginRunMenuItemParams; result: PluginRunResult };
  /** One palette query for one `shell.search` provider; `value` is its answer as is. */
  "plugin.search": { params: PluginSearchParams; result: PluginCallResult };
  "plugin.refreshStatus": { params: PluginRefreshStatusParams; result: PluginRefreshStatusResult };
  "plugin.view": { params: PluginViewParams; result: PluginViewResult };
  "plugin.restart": { params: PluginRestartParams; result: unknown };
  /**
   * Reads a plugin's `plugin.json` again and restarts it in every workspace (instance-wide);
   * every connection then gets `plugin.reloaded`. `-32602`: the manifest no longer reads or names
   * another id, the plugin left as it was; `-32001`: unknown plugin.
   */
  "plugin.reload": { params: PluginReloadParams; result: PluginReloadResult };
  /** Grants in one workspace exactly what `plugin.reload` said is new there; `-32002` `changed`, `-32003` busy. Answers `{}`. */
  "plugin.grantNew": { params: PluginGrantNewParams; result: unknown };
  /** What the added plugins' manifests, as read at start, ask for beyond their grants, in `plugin.reload`'s shape; changes nothing. */
  "plugin.ungranted": { params: PluginUngrantedParams; result: PluginUngrantedResult };
  /** The card that showed `permissions` closed without granting them: not asked again. Answers `{}`. */
  "plugin.dismissNew": { params: PluginDismissNewParams; result: unknown };
  /** A plugin's store page, from its manifest; instance-wide, so no workspace. */
  "plugin.details": { params: PluginDetailsParams; result: PluginDetailsResult };
  /** One image its manifest declared (logo, screenshots, `aboutImages`), base64. */
  "plugin.asset": { params: PluginAssetParams; result: PluginAssetResult };
  /** What one Add would add and grant (requirements first, the plugin last); changes nothing. */
  "plugin.addPlan": { params: PluginAddPlanParams; result: PluginAddPlanResult };
  /**
   * Adds a plugin found, and its missing requirements, to a workspace, granting all they ask: only
   * with the plan the person confirmed; refused `-32002` `changed` when the manifests moved since.
   */
  "plugin.add": { params: PluginAddParams; result: PluginAddResult };
  /** Removes a plugin from a workspace and stops its process there; answers `{}`. */
  "plugin.remove": { params: PluginRemoveParams; result: unknown };
  /** Takes entries out of a plugin's grant in a workspace, all or none; `-32002` `changed`, `-32003` busy. */
  "plugin.revoke": { params: PluginRevokeParams; result: PluginRevokeResult };
  /** The workspace's plugins, as the topic's snapshot. */
  "plugin.list": { params: PluginListParams; result: PluginsSnapshot };
  /**
   * Reads a folder or a zip and says what installing it would do (instance-wide); kept under
   * `planId` for 10 minutes. `-32002` with InstallRefusalData when it cannot be read.
   */
  "plugin.installPlan": { params: PluginInstallPlanParams; result: PluginInstallPlanResult };
  /** Downloads a plugin from a source, checked against its signed metadata, and plans its install; confirmed with `plugin.install`. */
  "plugin.sourcePlan": { params: PluginSourcePlanParams; result: PluginSourcePlanResult };
  /** Installs exactly the plan shown; every window then gets `plugin.installedChanged`. */
  "plugin.install": { params: PluginInstallParams; result: PluginInstallResult };
  /** Puts the version an install replaced back. */
  "plugin.undoInstall": { params: PluginUndoInstallParams; result: PluginInstallResult };
  /** Removes an installed plugin from disk; refused `in-use` while workspaces have it added. */
  "plugin.uninstall": { params: PluginUninstallParams; result: PluginUninstallResult };
  /** The person's key bindings (overrides of the defaults) and the reserved keys; instance-wide. */
  "keys.list": { params: Record<string, never>; result: KeysListResult };
  /** Sets overrides, all or none; answers the whole list. */
  "keys.set": { params: KeysSetParams; result: KeysListResult };
  /** Back to the defaults for some commands or owners; answers the whole list. */
  "keys.reset": { params: KeysResetParams; result: KeysListResult };
  /** Links resolved by the owners of their schemes, one result per link, in order. */
  "link.resolve": { params: LinkResolveParams; result: LinkResolveResult };
  /** Lines of a command's saved output (`out_<n>`), at most 5,000 a page. */
  "conversation.output": { params: ConversationOutputParams; result: OutputPage };
  /**
   * One folder's entries (folders first, at most 2,000; `more` counts the rest); no `path`: the
   * top. With `workspace` and `plugin`, only within that plugin's granted folders; `-32007` refused.
   */
  "fs.list": { params: FsListParams; result: FsListResult };
  /** What one path is (a typed path checked), scoped as `fs.list`. */
  "fs.stat": { params: FsStatParams; result: FsStatResult };
  /** A plugin's settings page in a workspace: its schema and its settings now. */
  "plugin.settings": { params: PluginSettingsParams; result: SettingsPage };
  /** Saves one setting from the form (`-32602` when it fails its schema); answers the page. */
  "plugin.settings.set": { params: PluginSettingsSetParams; result: SettingsPage };
  /** One setting back to its default; answers the page. */
  "plugin.settings.reset": { params: PluginSettingsResetParams; result: SettingsPage };
  /** Approves a `sensitive` value read from the file; answers the page. */
  "plugin.settings.approve": { params: PluginSettingsApproveParams; result: SettingsPage };
  /** A page of the bell, newest first, older than `before`; `unread` counts every unread entry. */
  "notifications.list": { params: NotificationsListParams; result: NotificationsListResult };
  /** Marks entries read; answers those that became read and how many are left unread. */
  "notifications.markRead": { params: NotificationsMarkReadParams; result: NotificationsReadParams };
  /** Marks every entry read, or one workspace's; answers as `notifications.markRead`. */
  "notifications.markAllRead": { params: NotificationsMarkAllReadParams; result: NotificationsReadParams };
  /** Removes entries by id, or every entry of a conversation (read or not); answers what was removed and the counts after. */
  "notifications.dismiss": { params: NotificationsDismissParams; result: NotificationsDismissedParams };
  /** Totals of a workspace's Activity per plugin over 24 h, 7 days or all kept. */
  "activity.usage": { params: ActivityUsageParams; result: ActivityUsageResult };
  /** Finds a plugin's granted programs again (path, version, state) and records them in its grant. */
  "plugin.detectPrograms": { params: PluginDetectProgramsParams; result: PluginDetectProgramsResult };
  /** A view of the plugin mounted (tab, pane, viewer): it is not stopped idle while one is open. Answers `{}`. */
  "plugin.viewOpened": { params: PluginViewOpenParams; result: unknown };
  /** That view went; matched one for one with `viewOpened`. Answers `{}`. */
  "plugin.viewClosed": { params: PluginViewOpenParams; result: unknown };
  /** A view watches paths of its plugin's granted folders; changes come as `plugin.event` `fs.changed` `{ id, paths }`. Answers `{}`. */
  "fs.watch": { params: FsWatchParams; result: unknown };
  /** Ends a watch (also ended with the connection). Answers `{}`. */
  "fs.unwatch": { params: FsUnwatchParams; result: unknown };
  /** Shows a folder in the file manager; needs the plugin's `reveal` grant. */
  "plugin.reveal": { params: PluginRevealParams; result: PluginRevealResult };
  // The phone pairing (a plugin with the `pairing` grant, through `papote:phone.*` host calls). Answers
  // `{ available, reason?, mode, enabled, url?, fingerprint?, addresses? }`; `url` holds the access
  // key: keep it nowhere and never log it.
  "phone.pairing": { params: PhoneParams; result: PhonePairing };
  "phone.enable": { params: PhoneParams; result: PhonePairing };
  "phone.disable": { params: PhoneParams; result: PhonePairing };
  /** A view's own store, per workspace and plugin: the values of `keys`, or every one. `-32001` NotFoundData when not added. */
  "plugin.state.get": { params: PluginStateGetParams; result: PluginStateGetResult };
  /** Keeps one value (`null` removes it); `-32602` for a bad key or a limit (16 KiB, 200 keys, 256 KiB). Answers `{}`. */
  "plugin.state.set": { params: PluginStateSetParams; result: unknown };
  // The secret store (wiki: Secrets › As built). Refusals are `-32002` with `SecretsRefusalData`.
  // Never log these methods' params: they carry passwords and values.
  "secrets.status": { params: Record<string, never>; result: SecretStoreStatus };
  "secrets.unlock": { params: SecretsUnlockParams; result: SecretStoreStatus };
  "secrets.lock": { params: Record<string, never>; result: SecretStoreStatus };
  "secrets.setPassword": { params: SecretsSetPasswordParams; result: SecretStoreStatus };
  "secrets.useVault": { params: SecretsUseVaultParams; result: SecretStoreStatus };
  "secrets.list": { params: SecretsListParams; result: PluginSecrets };
  "secrets.set": { params: SecretsSetParams; result: PluginSecrets };
  "secrets.clear": { params: SecretsClearParams; result: PluginSecrets };
  /** The only answer that holds a value: for this window, on the press of Show or Copy. Keep it nowhere. */
  "secrets.reveal": { params: SecretsRevealParams; result: SecretsRevealResult };
  /** A plugin's secret setting's value, for this window, on the press of Show on its settings page. Keep it nowhere. */
  "secrets.revealSetting": { params: SecretsRevealSettingParams; result: SecretsRevealResult };
}
export type Method = keyof Methods;

/** A failed request, as the server (or a lost socket) answered it. */
export class RpcFailure extends Error {
  override name = "RpcFailure";
  readonly code: number;
  readonly data: unknown;
  constructor(error: RpcError) {
    super(error.message);
    this.code = error.code;
    this.data = error.data;
  }
}

export function encodeRequest(id: number, method: string, params: unknown): string {
  return nativeStringify({ jsonrpc: "2.0", id, method, params });
}
