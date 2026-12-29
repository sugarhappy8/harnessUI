// Plain words for Network contacts, Browser chats, and My computers (Connect).

/** [0.6.0 E6.4] Settings → What this app contacted. */
export const NETWORK_CONTACTS = {
  tab: "What this app contacted",
  title: "What this app contacted",
  intro:
    "Every time harnessUI tried to reach another computer since it started. Only the time, reason and server address are kept, in memory only — never what was sent, never paths or keys, and cleared when you quit.",
  columns: {
    when: "When",
    why: "Why",
    address: "Address",
  },
  refresh: "Refresh",
  empty: "Nothing has left this computer since harnessUI started.",
  outside:
    "Not in this list: the agent's browser, git commands, the update download, external MCP server programs, and terminal commands.",
  reason: {
    ModelSearchAndDownload: "Searching for or downloading a model",
    BackendDownload: "Downloading a graphics engine",
    CatalogRefresh: "Refreshing the model list",
    UpdateCheck: "Checking for updates",
    RemoteEndpoint: "Chatting with an endpoint",
    RemoteMcpServer: "Talking to a remote MCP server",
    LocalEndpointProbe: "Looking for Ollama or LM Studio",
    WebSearch: "Web search",
    ReadingSources: "Reading a web page or documentation",
    Studio: "Studio with a cloud endpoint",
    StudioOnThisComputer: "Studio, getting a model or its engine",
    Voice: "Voice, getting a voice model",
    SpeechModel: "Getting the speech model",
    ReverseEngineeringDownload: "Downloading reverse-engineering tools",
    AgentBrowserDownload: "Downloading the agent's browser",
    MyComputers: "My computers (paired on the same network)",
    MyComputersRelay: "My computers relay (use from anywhere)",
    McpSignIn: "Signing in to an MCP server",
  } as Record<string, string>,
  relative: (atMs: number, nowMs: number = Date.now()): string => {
    const diffSec = Math.max(0, Math.round((nowMs - atMs) / 1000));
    if (diffSec < 45) return "Just now";
    const diffMin = Math.round(diffSec / 60);
    if (diffMin === 1) return "1 minute ago";
    if (diffMin < 60) return `${diffMin} minutes ago`;
    const diffHr = Math.round(diffMin / 60);
    if (diffHr === 1) return "1 hour ago";
    if (diffHr < 24) return `${diffHr} hours ago`;
    const diffDays = Math.round(diffHr / 24);
    return diffDays === 1 ? "1 day ago" : `${diffDays} days ago`;
  },
} as const;

/** [0.6.0 E4.2] Per-chat browser isolation, Keep sign-ins, and Clear saved sign-ins. */
export const BROWSER_CHATS = {
  settingsLine:
    "Each chat gets its own browser in memory, so cookies and sign-ins in one chat are never seen in another and are forgotten when the chat is deleted, the browser restarts or the app quits. It never sees your own browser's cookies, logins or history. Form submissions and leaving a site always ask.",
  keepLabel: "Keep sign-ins for this chat",
  keepHelp:
    "Off by default: this chat's browser forgets cookies and sign-ins when the chat is deleted, the browser restarts or the app quits. Turn on to use the saved profile on disk (shared only with other chats that turn this on).",
  savedHeading: "Saved sign-ins",
  savedHelp:
    "Only chats with Keep sign-ins for this chat turned on use the saved profile on disk. Clearing it signs those chats out and deletes only the app's own browser profile folder.",
  clearButton: "Clear saved sign-ins",
  clearing: "Clearing…",
  clearConfirm:
    "Clear saved sign-ins? This stops the agent's browser if it is running and deletes the app's saved browser profile folder (cookies and sign-ins kept by chats with Keep sign-ins on). Your own browser is not touched.",
  cleared: "Saved sign-ins were cleared.",
} as const;

/** [0.6.0 CN1.15] Every word shown by Connect Part 1 & Part 2 (Settings → My computers, pairing dialogs,
 *  model menu, chat header chip, host using bar, status corner, and computer failure messages). */
export const CONNECT = {
  tab: "My computers",
  title: "My computers",
  intro:
    "Use a model loaded on one of your computers from another on the same WiFi, or away from home when you switch on Use from anywhere. Your chats, files, tools and keys stay on the computer you sit at.",
  thisComputer: "This computer",
  nameLabel: "Name of this computer",
  nameEmpty: "Give this computer a name.",
  sharingSwitch: "Let my other computers use this computer's models",
  sharingHelp:
    "Off by default. Only computers you pair with can reach this one, encrypted, on the same network.",
  stateReady: "Ready on this network",
  stateOff: "Off",
  stateNotRunning: "On, but not running yet",
  stateBlocked: "Blocked",
  allowRemoteLoad: "Let them choose which model is loaded here",
  allowRemoteLoadHelp:
    "Off by default. Paired computers can ask this one to load another of your installed chat models.",
  autoStopLabel: "Stop sharing after no use",
  autoStopHour: "1 hour",
  autoStopDay: "1 day",
  autoStopNever: "Never",
  keepAwake: "Keep this computer awake while sharing is on",
  keepAwakeHelp:
    "Prevents sleep while sharing is on. A sleeping computer can't be woken from another one.",
  pairedComputers: "Paired computers",
  nonePaired: "No computers paired yet.",
  pairButton: "Pair with another computer",
  canUseMine: "Can use this computer",
  iUseTheirs: "Use its models from here",
  remove: "Remove",
  removeConfirm: (name: string) =>
    `Remove ${name}? It will no longer be able to use this computer, and you won't be able to use its models until you pair again.`,
  removeConfirmButton: "Remove",
  cancel: "Cancel",

  routeLan: "on the same network",
  routeDirect: "over a direct connection",
  routeRelay: "through a relay",
  connectedLan: "Connected now · on the same network",
  connectedDirect: "Connected now · direct connection",
  connectedRelay: "Connected now · through a relay",
  connecting: "Connecting…",
  notConnected: "Not connected",
  unreachableShort: "Can't be reached",
  notSharingShort: "Sharing is off",
  notAllowedShort: "Not allowed",
  removedShort: "Removed on the other computer",
  newerShort: "Has a newer harnessUI",
  olderShort: "Has an older harnessUI",
  noModelShort: "No model loaded",

  pairTitle: "Pair with another computer",
  chooseShow: "Show a code on this computer",
  chooseShowHelp: "Let another computer use this one's models.",
  chooseJoin: "Scan or type the code from the other computer",
  chooseJoinHelp: "Use the other computer's models from here.",
  showSteps:
    "On your other computer, open Settings → My computers → Pair with another computer, then scan this picture, type the six numbers, or paste the copied code.",
  worksOnceFor: (time: string) => `Works once, for ${time} more.`,
  sameNetworkNote: "Both computers must be on the same network unless Use from anywhere is switched on.",
  codeExpired: "This code expired.",
  showNewCode: "Show a new code",
  scanTab: "Scan the picture",
  typeTab: "Type the numbers",
  scanAgain: "Scan again",
  scanEnded: "The camera was switched off after five minutes. Scan again when the other computer shows its code.",
  scanLine1: "Hold the other computer's code in front of the camera.",
  scanLine2: "The camera is used only while this tab is open, and nothing is saved.",
  noCamera: "No camera was found on this computer. Type the six numbers or paste the code instead.",
  cameraDenied:
    "Camera access was denied. Allow the camera in system settings, or type the six numbers or paste the code instead.",
  cameraFailed:
    "The camera could not be started. Close other apps that use it, or type the six numbers or paste the code instead.",
  nearbyLabel: "Computers showing a code on this network",
  nearbyEmpty: "No computer is showing a code on this network yet.",
  nearbyRefresh: "Look again",
  codeInputLabel: "Six-digit code",
  codeInputPlaceholder: "123 456",
  pairAction: "Pair",
  dontPairAction: "Don't pair",
  hostQuestion: (name: string) => `${name} wants to pair with this computer`,
  checkCodeLabel: "Check that both screens show this code",
  waitingForHost: (name: string) => `Waiting for ${name} to press Pair…`,
  pairedSuccess: (name: string) => `Paired with ${name}.`,
  done: "Done",

  refusalExpired: "This code expired. Show a new code and try again.",
  refusalWrong: "Those numbers didn't match. Check them and try again.",
  refusalUsed: "This code was already used. Show a new code to pair another computer.",
  refusalDeclined: "Pairing wasn't accepted on the other computer. Nothing was saved.",
  /** The same two on the computer that showed the code and asked its own user. */
  hostDeclined: "You chose not to pair. Nothing was saved.",
  hostTimedOut: "Nobody answered on this computer in time. Nothing was saved.",
  refusalTimedOut: "The other computer didn't answer in time. Try again.",
  refusalTooManyTries: "Too many wrong tries. The code closed — show a new one to try again.",
  refusalTooManyCodes: "You've opened many codes in the last hour. Wait a while before showing another.",
  refusalNotGenuine: (name: string) => `This doesn't look like ${name}. Nothing was saved.`,
  refusalUnreachable:
    "Couldn't reach the other computer. Check that both are on the same network and not behind a VPN.",
  newerCode:
    "This code comes from a newer harnessUI. Update this computer, or type the numbers instead.",
  tooManyComputers:
    "You've paired 16 computers, the most harnessUI keeps. Remove one before pairing another.",
  pairKeychain:
    "The system keychain didn't save the pairing, so nothing was kept. Unlock the keychain and pair again.",

  modelOnComputer: (model: string, computer: string) => `${model} — on ${computer}`,
  loadOnComputer: (computer: string) => `Load a model on ${computer}…`,
  loadOnComputerTitle: (computer: string) => `Load a model on ${computer}`,
  loadOnComputerEmpty: "No other chat models are installed there.",
  loadOnComputerFailed: (computer: string) => `The model did not load on ${computer}.`,
  /** Why the other computer did not load it: its own sentence, or words for the codes it answers with. */
  loadOnComputerWhy: (computer: string, reason: string | null | undefined) => {
    switch (reason) {
      case "not_allowed":
        return `${computer} isn't letting other computers load models on it. There, in Settings → My computers, switch on "Let them choose which model is loaded here".`;
      case "unknown_key":
        return `${computer} no longer offers that model. Open the model menu again and choose from its new list.`;
      case "not_available":
      case "":
      case null:
      case undefined:
        return `Try again in a moment. If it keeps happening, restart harnessUI on ${computer}.`;
      default:
        return reason;
    }
  },
  loadingModelOn: (model: string, computer: string) => `Loading ${model} on ${computer}…`,
  chipTooltip: (computer: string, routePhrase: string) =>
    `Thinking happens on ${computer}, ${routePhrase}. Your files, tools and chats stay on this computer.`,
  usingBar: (name: string) => `${name} is using this graphics card.`,
  usingBarStop: "Stop",
  usingBarStopped: "Sharing is off.",
  usingBarSwitchOn: "Switch on again",
  usedBy: (name: string) => `Used by ${name}`,
  queueWaiting: (computer: string) => `Waiting for ${computer} to finish another reply…`,
  loadedNotice: (guest: string, model: string) => `${guest} loaded ${model} on this computer.`,
  autoStoppedNotice: "Sharing switched off automatically after no paired computer used it.",

  endpointsManaged: "Managed in Settings → My computers.",
  otherAppsSeeMyComputers: "To use this computer from your other computers, see My computers.",
  tunnelKeyMissing:
    "This computer's key is missing from the keychain. Remove it in Settings → My computers, then pair again.",
  unreachableNext:
    "Wake it or open harnessUI there, then choose Regenerate. Or pick a model on this computer.",

  errUnreachable: (name: string) => `${name} can't be reached right now.`,
  errNotSharing: (name: string) =>
    `${name} has sharing switched off. Switch it on there in Settings → My computers.`,
  errNotAllowed: (name: string) =>
    `${name} isn't allowing this computer to use its models. Allow it there in Settings → My computers.`,
  errRemoved: (name: string) =>
    `${name} removed this computer. Pair again if you want to use it.`,
  errNewer: (name: string) =>
    `${name} has a newer harnessUI. Update this computer to keep using it.`,
  errOlder: (name: string) =>
    `${name} has an older harnessUI. Update harnessUI there to keep using it.`,
  errBusy: (name: string) => `${name} is busy with other requests right now. Try again in a moment.`,
  errBusyHere: (name: string) => `${name} is writing a reply. Try again when it's done.`,
  modelChanged: (name: string) => `${name} switched to another model mid-reply.`,
  stoppedThere: (name: string) => `${name} stopped sharing mid-reply.`,

  noticeMacTitle: "macOS will ask for Local Network access",
  noticeMacBody:
    "Allow harnessUI to find devices on local networks so your computers can find each other on the same WiFi.",
  noticeWinTitle: "Windows Firewall may ask to allow harnessUI",
  noticeWinBody:
    "Tick Private networks and choose Allow so your other computers on the same WiFi can reach this one.",
  noticeContinue: "Continue",
  blockedLocalNetwork:
    "macOS blocked Local Network access for harnessUI. Turn it on in System Settings → Privacy & Security → Local Network, then restart harnessUI.",
  openSystemSettings: "Open System Settings",
  blockedPublicProfile:
    "Windows marks this network as Public, which blocks local discovery between your computers.",
  blockedPublicSteps: [
    "Open Windows Settings → Network & internet → Wi-Fi (or Ethernet) and set Network profile type to Private.",
    "Or allow harnessUI on Public networks in Windows Defender Firewall.",
  ],
  blockedCheckAgain: "Check again",
  blockedChecking: "Checking…",
  blockedRelayHint: "On public Wi-Fi? Turn on Use from anywhere (relay) below instead.",
  blockedFirewall:
    "No paired computer has been able to reach this one. Check that Windows Firewall allows harnessUI on Private networks and that neither computer is on a VPN.",

  // [0.5.0 CN2.13] Words for using from anywhere (Connect Part 2 relay).
  relaySwitch: "Use from anywhere",
  relaySwitchHelp:
    "Off by default. Reach your paired computers when they are not on the same WiFi by using one relay you choose.",
  relayNoticeTitle: "What a relay can and cannot see",
  relayNoticeBody:
    "Your chats stay encrypted end to end between your computers; a relay cannot read or change them. It can see both computers' public internet addresses and when they talk.",
  relayKindN0: "n0's free public relay",
  relayKindOwn: "My own relay",
  n0Who:
    "n0's relay is run by n0, the company that makes iroh, the connection library harnessUI uses. It passes your computers' messages along without being able to read them. It sees both computers' internet addresses and when they talk.",
  relayRegionLabel: "Region",
  relayRegionPlaceholder: "Choose a region…",
  relayRegionUse1: "North America, east",
  relayRegionUsw1: "North America, west",
  relayRegionEuc1: "Europe",
  relayRegionAps1: "Asia and Pacific",
  relayChooseRegionFirst: "Choose a region first.",
  relayUrlLabel: "Relay address",
  relayUrlPlaceholder: "https://relay.example.com",
  relaySave: "Save relay",
  relayStateConnecting: "Connecting to the relay…",
  relayStateReady: "Ready from anywhere",
  relayStateUnreachable: "Can't reach the relay. Your home network still works.",
  relayStateRefused:
    "Your relay refused this computer. Put this computer's id on the relay's list, then try again.",
  relayStateCertificate:
    "Your relay's certificate couldn't be checked. Check the relay's address.",
  relayBadAddress:
    "That isn't a relay address this app can use. It must start with https:// and name the server.",
  thisComputerId: "This computer's id",
  copy: "Copy",
  copied: "Copied",
  sameRelayOffer: (name: string) => `Use the same relay as ${name}?`,
  useSameRelay: "Use the same relay",
  copyCode: "Copy code",
  pasteTab: "Paste the code instead",
  pasteInputLabel: "Code from the other computer",
  pasteInputPlaceholder: "HUI1-…",
  pasteNotOurs: "That isn't a harnessUI pairing code.",
  relayNeededPrompt:
    "This code uses a relay this computer isn't set to use. Use the same relay?",
  typedSameNetworkLine:
    "Typing the numbers works only when both computers are on the same network. Away from home, scan the picture or paste the code.",
  ownRelayReminder:
    "Before pairing through your own relay, put this computer's id on your relay's list of allowed computers.",

  // CN4 — Split models across two computers on the home network
  lendMemory: (name: string) => `Let ${name} use this computer's memory`,
  borrowMemory: (name: string) => `Use ${name}'s memory too`,
  memoryHelp:
    "Home network only. Automatically splits big local chat models across both computers based on free memory; needs the same app version on both.",
  clearSharedCache: "Clear shared cache",
  clearedSharedCache: "Shared cache cleared.",
  remoteModelsGroup: "Use models remotely",
  splitGroupTitle: "Split big models across both computers",
  splitAutoBadge: "Auto-balanced by free memory",
  splitReadyHint: "Ready to split (home network)",
  splitBusyHint: (name: string) => `Busy — ${name} has a model loaded`,
  splitNotLanHint: "Connect on the same home network to split",
  splitOffHint: "Switch on sharing on both computers",
  splitConnecting: (peer: string) => `Connecting to ${peer} to share model load…`,
  /** The shares are `null` when the engine works out the split itself (As much as fits). */
  splitLoading: (localPct: number | null, peer: string, remotePct: number | null) =>
    localPct === null || remotePct === null ? `Split with ${peer}` : `Split ${localPct}/${remotePct}% with ${peer}`,
  splitActiveChip: (peer: string, localPct: number | null, remotePct: number | null) =>
    localPct === null || remotePct === null ? `Split · ${peer}` : `Split · ${peer} ${localPct}/${remotePct}%`,
  splitActiveDetail: (
    localPct: number,
    localMem: string | null,
    peer: string,
    remotePct: number,
    remoteMem: string | null,
  ) =>
    `Auto-balanced by free memory: This computer ${localPct}%${localMem ? ` (${localMem} free)` : ""} · ${peer} ${remotePct}%${remoteMem ? ` (${remoteMem} free)` : ""}`,
  splitActiveFitted: (peer: string) => `The engine shares this model between this computer and ${peer} as it fits.`,
  splitFallbackChip: (peer: string) => `Loaded locally · ${peer} unavailable`,
  splitFallback: (peer: string, reason: string | null | undefined) => {
    switch (reason) {
      case "modelLoaded":
        return `Loaded on this computer only — ${peer} already has a model loaded.`;
      case "notAllowed":
        return `Loaded on this computer only — on ${peer}, open Settings → My computers and, for this computer, turn on "Can use this computer" and "Let … use this computer's memory".`;
      case "notSharing":
        return `Loaded on this computer only — turn on sharing on ${peer} in Settings → My computers.`;
      case "engineMismatch":
        return `Loaded on this computer only — update harnessUI on both computers so their model engines match.`;
      case "unreachable":
        return `Loaded on this computer only — couldn't reach ${peer} on your home network.`;
      default:
        return `Loaded on this computer only — ${peer} wasn't available to share memory.`;
    }
  },
  splitPickerTitle: "Split model load across 2 computers",
  splitPickerToggle: (peer: string) => `Share load with ${peer}`,
  splitPickerAutoNote: "Auto-balanced by free memory on both computers (home network)",
  splitPickerSetup: "Setup",
  splitPickerReloadHint: "Restart model to apply split",
  splitNeedPairHint: "Need more memory? Pair a second computer in Settings → My computers to split big models.",
  splitOpenMyComputers: "Manage sharing…",
  stateNeedsNetworkFix: "Needs network fix",
  pairGuideTitle: "Connect a second computer in 2 steps",
  pairGuideStep1: "Open harnessUI on your other computer and go to Settings → My computers.",
  pairGuideStep2: "Choose Pair with another computer to link them with a QR code or 6-digit code.",
} as const;

