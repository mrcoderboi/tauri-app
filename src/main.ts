import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Page = "home" | "play" | "store" | "logs" | "settings";

type SettingsCategory =
  | "appearance"
  | "java"
  | "launcher"
  | "downloads"
  | "accounts"
  | "proxy"
  | "services"
  | "tools"
  | "about";

type Instance = {
  id: string;
  name: string;
  minecraft_version: string;
  loader: string;
  loader_version: string;
  icon: string;
  game_directory: string;
  created_at: number;
  last_played: number | null;
  play_time: number;
};

type MinecraftVersion = {
  id: string;
  kind: string;
  release_time: string;
};

type LogEntry = {
  timestamp: number;
  source: string;
  instance_id: string | null;
  level: "INFO" | "WARN" | "ERROR" | "DEBUG";
  message: string;
};

type CrashReportSummary = {
  name: string;
  excerpt: string;
};

type AccountRecord = {
  id: string;
  username: string;
  uuid: string;
  skin_url: string | null;
  status: string;
  status_detail: string;
  is_default: boolean;
  last_refreshed: number;
};

type ElyAccountRecord = {
  id: string;
  username: string;
  uuid: string;
  last_verified: number;
};

type ElyAccountState = {
  account: ElyAccountRecord | null;
  message: string;
};

type ElyOAuthStatus = {
  configured: boolean;
  client_id: string;
  redirect_uri: string;
};

type MinecraftAnalytics = {
  total_play_time_seconds: number;
  weekly_play_time: [string, number][];
  monthly_play_time: [string, number][];
  most_played_versions: [string, number][];
  recent_instances: string[];
  most_used_instances: [string, number][];
  most_used_loaders: [string, number][];
  sessions: {
    id: string;
    instance_name: string;
    minecraft_version: string;
    loader: string;
    start_time: number;
    end_time: number | null;
    duration_seconds: number;
  }[];
  favorite_servers: string[];
  most_played_servers: [string, number][];
  recent_servers: [string, number][];
};

type ToolValidation = {
  exists: boolean;
  kind: string;
  executable: boolean;
};

type ProxyTestResult = {
  status: number;
  active: string;
};

type MetadataTestResult = {
  status: number;
  versions: number;
};

type SystemMemoryInfo = {
  total_ram_mb: number;
  available_ram_mb: number;
  recommended_min_mb: number;
  recommended_max_mb: number;
};

type JavaRuntimeInfo = {
  version: string;
  vendor: string;
  architecture: string;
  executable: string;
};

type JavaConfiguration = {
  min_ram_mb: number;
  max_ram_mb: number;
  executable: string;
  jvm_args: string;
  skip_checks: boolean;
  auto_select: boolean;
  auto_download: boolean;
};

const DEFAULT_JVM_ARGUMENTS = "-XX:+UseG1GC";

type JavaCompatibilityResult = {
  executable: string;
  version: string;
  vendor: string;
  architecture: string;
  required_major: number;
  compatible: boolean;
  message: string;
};

type ManagedJavaRuntime = {
  id: string;
  name: string;
  version: string;
  vendor: string;
  architecture: string;
  executable: string;
  installation_location: string;
  status: string;
};

type MojangRuntimeOption = {
  runtime_name: string;
  major_version: number;
  manifest_url: string;
};

type JavaDownloadProgress = {
  percent: number;
  message: string;
};

type SavedAccentColor = {
  id: string;
  name: string;
  hex: string;
};

type ThemePackInfo = {
  id: string;
  name: string;
  version: number;
  tokens: Record<string, string>;
};

type IconThemeInfo = {
  id: string;
  name: string;
  version: number;
  icons: Record<string, string[]>;
};

type UpdateCheckResult = {
  current_version: string;
  available_version: string;
  release_name: string;
  release_notes: string;
  release_url: string;
  update_available: boolean;
};

type LauncherFolderSettings = {
  instances: string;
  templates: string;
  icons: string;
  mods: string;
  java: string;
  skins: string;
  downloads: string;
};

type InstanceDirectoryEntry = {
  directory: string;
  accessible: boolean;
};

let instances: Instance[] = [];
let selectedInstanceId: string | null = null;
let logSource: "launcher" | "instance" = "launcher";
let selectedLogInstanceId: string | null = null;
let logEntries: LogEntry[] = [];
let activePage: Page | null = null;
let rainbowAnimationFrame: number | null = null;
let rainbowActive = false;
let rainbowClickCount = 0;
let rainbowFirstClickAt = 0;
let logLevelFilter = "ALL";
let logSearch = "";
let logAutoScroll = true;
let crashReports: CrashReportSummary[] = [];
let accounts: AccountRecord[] = [];
let accountAuthenticationInFlight = false;
let accountStatusMessage = "";
let elyAccount: ElyAccountRecord | null = null;
let elyOAuthStatus: ElyOAuthStatus | null = null;
let elyStoreStatus = "Loading Ely.by account...";
let settingsCategory: SettingsCategory = "appearance";
let activeIconTheme: Record<string, string[]> | null = null;

const ACCENT_PRESETS = [
  { name: "Ruby Red", hex: "#E53935" },
  { name: "Ocean Blue", hex: "#2196F3" },
  { name: "Indigo", hex: "#3F51B5" },
  { name: "Violet", hex: "#7C4DFF" },
  { name: "Purple", hex: "#9C27B0" },
  { name: "Pink", hex: "#E91E63" },
  { name: "Coral", hex: "#FF7043" },
  { name: "Orange", hex: "#FF9800" },
  { name: "Amber", hex: "#FFC107" },
  { name: "Green", hex: "#4CAF50" },
  { name: "Teal", hex: "#009688" },
  { name: "Cyan", hex: "#00BCD4" },
] as const;

const settingsCategories: { id: SettingsCategory; label: string }[] = [
  { id: "appearance", label: "Appearance" },
  { id: "java", label: "Java" },
  { id: "launcher", label: "Launcher" },
  { id: "downloads", label: "Downloads" },
  { id: "accounts", label: "Accounts" },
  { id: "proxy", label: "Proxy" },
  { id: "services", label: "Services & APIs" },
  { id: "tools", label: "Tools" },
  { id: "about", label: "About" },
];

const icon = (name: "arrow" | "plus" | "cube" | "clock" | "settings") => {
  const paths = {
    arrow: '<path d="m9 18 6-6-6-6" />',
    plus: '<path d="M12 5v14M5 12h14" />',
    cube: '<path d="m12 2 9 5-9 5-9-5 9-5Zm-9 9 9 5 9-5M3 15l9 5 9-5" />',
    clock: '<path d="M12 7v5l3 2M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z" />',
    settings:
      '<path d="M12 15.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7ZM19.4 15a1.7 1.7 0 0 0 .34 1.88l.06.06-2.83 2.83-.06-.06A1.7 1.7 0 0 0 15 19.4a1.7 1.7 0 0 0-1 .6l-.1.12V22h-4v-.88l-.1-.12a1.7 1.7 0 0 0-1-.6 1.7 1.7 0 0 0-1.88.34l-.06.06-2.83-2.83.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-.6-1l-.12-.1H3v-4h.88l.12-.1a1.7 1.7 0 0 0 .6-1 1.7 1.7 0 0 0-.34-1.88l-.06-.06 2.83-2.83.06.06A1.7 1.7 0 0 0 9 4.6a1.7 1.7 0 0 0 1-.6l.1-.12V3h4v.88l.1.12a1.7 1.7 0 0 0 1 .6 1.7 1.7 0 0 0 1.88-.34l.06-.06 2.83 2.83-.06.06A1.7 1.7 0 0 0 19.4 9a1.7 1.7 0 0 0 .6 1l.12.1H21v4h-.88l-.12.1a1.7 1.7 0 0 0-.6 1Z" />',
  };

  const customPaths = activeIconTheme?.[name];
  const markup = customPaths
    ? customPaths
        .map((path) => `<path d="${escapeAttribute(path)}" />`)
        .join("")
    : paths[name];
  return `<svg viewBox="0 0 24 24" aria-hidden="true">${markup}</svg>`;
};

const pageHeader = (eyebrow: string, title: string, description: string) => `
  <header class="page-header">
    <div>
      <p class="eyebrow">${eyebrow}</p>
      <h1>${title}</h1>
      <p class="page-description">${description}</p>
    </div>
  </header>
`;

const renderHome = () => `
  ${pageHeader(
    "Welcome back",
    "Your Minecraft, your way.",
    "Manage your installations and keep up with Ruby Client development.",
  )}

  <section class="hero-card">
    <div class="hero-copy">
      <span class="badge">Ruby Client v0.1</span>
      <h2>A clean home for every world.</h2>
      <p>
        Create organized Minecraft instances, choose your version and keep
        everything ready for the next adventure.
      </p>
      <button class="primary-button" type="button" data-navigate="play">
        View instances ${icon("arrow")}
      </button>
    </div>
    <div class="hero-art" aria-hidden="true">
      <div class="block block-a"></div>
      <div class="block block-b"></div>
      <div class="block block-c"></div>
      <div class="block block-d"></div>
    </div>
  </section>

  <div class="dashboard-heading">
    <div>
      <p class="eyebrow">Creator dashboard</p>
      <h2>Minecraft analytics</h2>
    </div>
    <button class="secondary-button" type="button" data-refresh-dashboard>Refresh</button>
  </div>

  <section class="analytics-grid" data-minecraft-analytics>
    <article class="analytics-card"><span class="card-label">Minecraft playtime</span><h3>Loading...</h3></article>
    <article class="analytics-card"><span class="card-label">Most-played versions</span><h3>Loading...</h3></article>
    <article class="analytics-card analytics-wide"><span class="card-label">Weekly playtime</span><div class="analytics-chart">Loading...</div></article>
    <article class="analytics-card analytics-wide"><span class="card-label">Monthly playtime</span><div class="analytics-chart">Loading...</div></article>
    <article class="analytics-card"><span class="card-label">Recently used instances</span><div>Loading...</div></article>
    <article class="analytics-card"><span class="card-label">Most-used instances</span><div>Loading...</div></article>
    <article class="analytics-card"><span class="card-label">Most-used mod loaders</span><div>Loading...</div></article>
    <article class="analytics-card"><span class="card-label">Favorite SMP servers</span><div data-favorite-server-list>Loading...</div></article>
    <article class="analytics-card"><span class="card-label">Most-played SMP servers</span><div>Loading...</div></article>
    <article class="analytics-card"><span class="card-label">Recently played servers</span><div>Loading...</div></article>
    <article class="analytics-card analytics-wide"><span class="card-label">Gaming session history</span><div data-session-history>Loading...</div></article>
  </section>

  <section class="recent-section">
    <div class="section-heading">
      <div>
        <p class="eyebrow">Quick access</p>
        <h2>Recently played</h2>
      </div>
    </div>
    <div class="empty-state compact">
      <div class="empty-icon">${icon("clock")}</div>
      <div>
        <h3>No recent instances yet</h3>
        <p>Played instances will appear here when launch support is available.</p>
      </div>
      <span class="coming-soon">Coming soon</span>
    </div>
  </section>
`;

const formatLastPlayed = (timestamp: number | null) => {
  if (!timestamp) return "Never played";
  const elapsed = Date.now() - timestamp * 1000;
  if (elapsed < 86_400_000) return "Played today";
  if (elapsed < 604_800_000) return `Played ${Math.floor(elapsed / 86_400_000)} days ago`;
  return `Played ${new Date(timestamp * 1000).toLocaleDateString()}`;
};

const sortedInstances = () => {
  const sort = getSetting<string>("launcher.instanceSort", "name");
  return [...instances].sort((a, b) => {
    if (sort === "lastPlayed") {
      return (b.last_played ?? 0) - (a.last_played ?? 0);
    }
    if (sort === "playtime") {
      return (b.play_time ?? 0) - (a.play_time ?? 0);
    }
    return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  });
};

const instanceCard = (instance: Instance) => `
  <article
    class="instance-card ${selectedInstanceId === instance.id ? "is-selected" : ""}"
    data-instance-id="${escapeAttribute(instance.id)}"
    tabindex="0"
  >
    <div class="instance-art instance-icon-${escapeAttribute(instance.icon || "grass")}">
      <span class="grass-top"></span>
      <span class="dirt"></span>
    </div>
    <div class="instance-details">
      <div>
        <span class="card-label">${escapeHtml(instance.loader === "vanilla" ? "Vanilla" : instance.loader)}</span>
        <h3>${escapeHtml(instance.name)}</h3>
        <p>Minecraft ${escapeHtml(instance.minecraft_version)}</p>
        <p class="instance-meta">
          ${instance.loader === "vanilla"
            ? "No mod loader"
            : `${escapeHtml(instance.loader)} ${escapeHtml(instance.loader_version)}`}
        </p>
      </div>
    </div>
    <div class="instance-footer">
      <span>${formatLastPlayed(instance.last_played)}</span>
      <span class="selected-mark">${selectedInstanceId === instance.id ? "Selected" : "Select"}</span>
    </div>
  </article>
`;

const selectedInstanceActions = () => {
  const instance = instances.find((item) => item.id === selectedInstanceId);
  if (!instance) return "";
  return `
    <section class="instance-actions-panel" aria-label="Selected instance actions">
      <div>
        <p class="eyebrow">Selected instance</p>
        <h2>${escapeHtml(instance.name)}</h2>
        <p>${escapeHtml(instance.minecraft_version)} · ${escapeHtml(instance.loader)}</p>
      </div>
      <div class="instance-action-buttons">
        <button
          class="primary-button"
          type="button"
          ${instance.loader === "vanilla" ? `data-launch-instance="${escapeAttribute(instance.id)}"` : "disabled"}
          title="${instance.loader === "vanilla" ? "Launch Minecraft" : "Loader launch support is coming soon"}"
        >
          Launch ${
            instance.loader === "vanilla"
              ? ""
              : '<span class="coming-soon-inline">Coming soon</span>'
          }
        </button>
        <button class="secondary-button" type="button" data-edit-instance="${escapeAttribute(instance.id)}">Edit</button>
        <button class="secondary-button" type="button" data-open-instance="${escapeAttribute(instance.id)}">Open folder</button>
        <button class="secondary-button" type="button" data-duplicate-instance="${escapeAttribute(instance.id)}">Duplicate</button>
        <button class="delete-button-wide" type="button" data-delete-instance="${escapeAttribute(instance.id)}">Delete</button>
      </div>
    </section>
  `;
};

const renderPlayToolbar = () => {
  const count = instances.length;
  if (getSetting("launcher.menuBar", false)) {
    return `
      <div class="instance-menu-bar" role="menubar" aria-label="Instance menu">
        <span class="menu-bar-label">Instances (${count})</span>
        <button class="menu-bar-item" type="button" role="menuitem" id="add-instance-button">
          ${icon("plus")} Add Instance
        </button>
      </div>
    `;
  }
  return `
    <div class="toolbar">
      <div class="toolbar-copy">
        <span class="count-badge">${count}</span>
        <span>${count === 1 ? "instance" : "instances"}</span>
      </div>
      <button class="primary-button" type="button" id="add-instance-button">
        ${icon("plus")} Add Instance
      </button>
    </div>
  `;
};

const renderPlay = () => `
  ${pageHeader(
    "Minecraft instances",
    "Play",
    "Create, organize and manage independent Minecraft installations.",
  )}

  ${renderPlayToolbar()}

  <section class="instance-grid" aria-label="Minecraft instances">
    ${
      instances.length
        ? sortedInstances().map(instanceCard).join("")
        : `
          <div class="empty-state instance-empty">
            <div class="empty-icon">${icon("cube")}</div>
            <h2>No Minecraft instances yet</h2>
            <p>Create an independent installation with a Minecraft version and optional mod loader.</p>
            <button class="secondary-button" type="button" id="empty-add-instance-button">
              ${icon("plus")} Add Instance
            </button>
          </div>
        `
    }
  </section>

  ${selectedInstanceActions()}
  <dialog class="instance-dialog" id="instance-editor-dialog">
    <form method="dialog" id="instance-editor-form">
      <div class="dialog-header">
        <div>
          <p class="eyebrow">Instance editor</p>
          <h2>Edit instance</h2>
        </div>
        <button class="dialog-close" type="button" id="instance-editor-close" aria-label="Close">×</button>
      </div>
      <label class="form-field">
        <span>Instance name</span>
        <input id="instance-editor-name" type="text" required />
      </label>
      <p class="form-status" id="instance-editor-status"></p>
      <div class="dialog-actions">
        <button class="secondary-button" type="button" id="instance-editor-cancel">Cancel</button>
        <button class="primary-button" type="submit">Save</button>
      </div>
    </form>
  </dialog>

  <div class="play-status" id="play-status" role="status" aria-live="polite"></div>

  <dialog class="instance-dialog wizard-dialog" id="instance-wizard">
    <form id="instance-form">
      <div class="dialog-header">
        <div>
          <p class="eyebrow">New installation</p>
          <h2>Add Instance</h2>
        </div>
        <button class="dialog-close" type="button" aria-label="Close" id="wizard-close">×</button>
      </div>

      <div class="wizard-steps">
        <span class="is-active">1. Configuration</span>
        <span>2. Installation</span>
      </div>

      <label>
        Instance name
        <input name="name" type="text" placeholder="My Minecraft" maxlength="32" required />
      </label>

      <div class="wizard-grid">
        <label>
          Minecraft version
          <select name="minecraft_version" id="minecraft-version-select" required>
            <option value="">Loading versions...</option>
          </select>
        </label>
        <label>
          Mod loader
          <select name="loader" id="loader-select" required>
            <option value="vanilla">Vanilla</option>
            <option value="fabric">Fabric</option>
            <option value="quilt">Quilt</option>
            <option value="forge" disabled>Forge — Coming soon</option>
            <option value="neoforge" disabled>NeoForge — Coming soon</option>
          </select>
        </label>
      </div>

      <label>
        Loader version
        <select name="loader_version" id="loader-version-select" disabled>
          <option value="">Vanilla has no loader version</option>
        </select>
      </label>

      <fieldset class="icon-fieldset">
        <legend>Instance icon</legend>
        <div class="icon-options">
          ${["grass", "stone", "oak", "diamond"]
            .map(
              (iconName, index) => `
                <label class="icon-option">
                  <input type="radio" name="icon" value="${iconName}" ${index === 0 ? "checked" : ""} />
                  <span class="instance-icon-preview instance-icon-${iconName}"></span>
                  <small>${iconName}</small>
                </label>
              `,
            )
            .join("")}
        </div>
      </fieldset>

      <section class="installation-summary" aria-live="polite">
        <p class="eyebrow">Installation summary</p>
        <div id="installation-summary">Select a Minecraft version to begin.</div>
      </section>

      <div class="wizard-status" id="wizard-status" role="status" aria-live="polite"></div>
      <div class="dialog-actions">
        <button class="secondary-button" type="button" id="wizard-cancel">Cancel</button>
        <button class="primary-button" type="submit" id="create-instance-submit">Create and install</button>
      </div>
    </form>
  </dialog>
`;

const formatLogTimestamp = (timestamp: number) =>
  new Date(timestamp * 1000).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });

const renderLogOutput = () => {
  const output = document.querySelector<HTMLElement>("#log-output");
  if (!output) return;
  const filtered = logEntries.filter((entry) => {
    const levelMatches =
      logLevelFilter === "ALL" || entry.level === logLevelFilter;
    const searchMatches =
      !logSearch ||
      entry.message.toLowerCase().includes(logSearch.toLowerCase());
    return levelMatches && searchMatches;
  });

  output.innerHTML = filtered.length
    ? filtered
        .map(
          (entry) => `
            <div class="log-line log-${entry.level.toLowerCase()}">
              <time>${formatLogTimestamp(entry.timestamp)}</time>
              <span class="log-level">${escapeHtml(entry.level)}</span>
              <span class="log-message">${escapeHtml(entry.message)}</span>
            </div>
          `,
        )
        .join("")
    : `
      <div class="log-empty">
        <h3>No matching log messages</h3>
        <p>Log messages will appear here when Ruby Client or Minecraft writes output.</p>
      </div>
    `;

  if (logAutoScroll) {
    output.scrollTop = output.scrollHeight;
  }
};

const renderCrashReports = () => {
  const container = document.querySelector<HTMLElement>("#crash-report-list");
  if (!container) return;
  container.innerHTML = crashReports.length
    ? crashReports
        .map(
          (report) => `
            <article class="crash-report">
              <h3>${escapeHtml(report.name)}</h3>
              <pre>${escapeHtml(report.excerpt)}</pre>
            </article>
          `,
        )
        .join("")
    : `
      <div class="empty-inline">No crash reports were found for the selected instance.</div>
    `;
};

const renderLogs = () => `
  ${pageHeader(
    "Console and diagnostics",
    "Logs",
    "View launcher output, Minecraft process logs and crash information.",
  )}

  <section class="log-toolbar" aria-label="Log selection and controls">
    <div class="log-selectors">
      <label>
        Log source
        <select id="log-source-select">
          <option value="launcher" ${logSource === "launcher" ? "selected" : ""}>Launcher logs</option>
          <option value="instance" ${logSource === "instance" ? "selected" : ""}>Minecraft game logs</option>
        </select>
      </label>
      <label>
        Instance
        <select id="log-instance-select" ${logSource !== "instance" || instances.length === 0 ? "disabled" : ""}>
          ${
            instances.length
              ? instances
                  .map(
                    (instance) =>
                      `<option value="${escapeAttribute(instance.id)}" ${
                        selectedLogInstanceId === instance.id ? "selected" : ""
                      }>${escapeHtml(instance.name)} — ${escapeHtml(instance.minecraft_version)}</option>`,
                  )
                  .join("")
              : '<option value="">No instances available</option>'
          }
        </select>
      </label>
    </div>
    <div class="log-control-row">
      <label class="log-search">
        <span>Search</span>
        <input id="log-search-input" type="search" value="${escapeAttribute(logSearch)}" placeholder="Search log output" />
      </label>
      <label>
        Level
        <select id="log-level-select">
          ${["ALL", "INFO", "WARN", "ERROR", "DEBUG"]
            .map(
              (level) =>
                `<option value="${level}" ${logLevelFilter === level ? "selected" : ""}>${level}</option>`,
            )
            .join("")}
        </select>
      </label>
      <button class="secondary-button" type="button" id="log-scroll-toggle">
        ${logAutoScroll ? "Pause auto-scroll" : "Resume auto-scroll"}
      </button>
      <button class="secondary-button" type="button" id="log-clear-button">Clear display</button>
      <button class="secondary-button" type="button" id="log-copy-button">Copy logs</button>
      <button class="secondary-button" type="button" id="log-save-button">Save logs</button>
    </div>
  </section>

  <section class="log-console" aria-label="Live log console">
    <div class="log-console-header">
      <div>
        <span class="console-status-dot"></span>
        <span id="log-current-source">${
          logSource === "launcher"
            ? "Launcher logs"
            : `${instances.find((instance) => instance.id === selectedLogInstanceId)?.name ?? "No instance"} — Minecraft game logs`
        }</span>
      </div>
      <span>INFO · WARN · ERROR · DEBUG</span>
    </div>
    <div class="log-output" id="log-output"></div>
  </section>

  <section class="crash-section">
    <div class="section-heading">
      <div>
        <p class="eyebrow">Crash information</p>
        <h2>Recent crash reports</h2>
      </div>
      <button class="secondary-button" type="button" id="open-crash-folder-button" ${
        !selectedLogInstanceId ? "disabled" : ""
      }>Open crash report folder</button>
    </div>
    <div class="crash-report-list" id="crash-report-list"></div>
  </section>

  <div class="play-status" id="log-status" role="status" aria-live="polite"></div>
`;

const renderStore = () => {
  const account = elyAccount;
  const oauth = elyOAuthStatus;
  return `
    <div data-ely-store>
      ${pageHeader(
        "Ely.by",
        "Store",
        "Connect your Ely.by account to access the Store.",
      )}
      ${
        account
          ? `
          <section class="store-account-card">
            <div>
              <p class="eyebrow">Ely.by account</p>
              <h2>${escapeHtml(account.username)}</h2>
              <p>UUID: ${escapeHtml(account.uuid)}</p>
            </div>
            <button class="secondary-button" type="button" data-ely-disconnect>Disconnect Account</button>
          </section>
          <section class="store-catalog">
            <div class="section-heading">
              <div>
                <p class="eyebrow">Catalog</p>
                <h2>Ely.by Store catalog</h2>
              </div>
            </div>
            <div class="empty-state compact">
              <h3>Catalog unavailable</h3>
              <p>The Ely.by OAuth API does not provide catalog or purchasing endpoints.</p>
            </div>
          </section>
          `
          : `
          <section class="store-lock">
            <div class="store-lock-copy">
              <p class="eyebrow">Account required</p>
              <h2>Ely.by Store locked</h2>
              <p>Connect a verified Ely.by account to access the Store.</p>
            </div>
            <div class="ely-oauth-config">
              <label>
                Ely.by OAuth Client ID
                <input type="text" data-ely-client-id value="${escapeAttribute(oauth?.client_id ?? "")}" autocomplete="off" />
              </label>
              <label>
                Ely.by OAuth Client Secret
                <input type="password" data-ely-client-secret placeholder="Stored securely" autocomplete="off" />
              </label>
              <span class="empty-inline">Redirect URI: ${escapeHtml(oauth?.redirect_uri ?? "http://127.0.0.1:8787/callback")}</span>
              <button class="secondary-button" type="button" data-ely-configure>Save OAuth Configuration</button>
            </div>
            <button class="primary-button" type="button" data-ely-connect ${
              oauth?.configured ? "" : "disabled"
            }>Connect Ely.by Account</button>
            <span class="store-status" data-ely-store-status>${escapeHtml(elyStoreStatus)}</span>
          </section>
          `
      }
    </div>
  `;
};

const settingRow = (
  title: string,
  description: string,
  control: string,
  status = "Coming soon",
) => `
  <div class="setting-row">
    <div class="setting-copy">
      <h3>${title}</h3>
      <p>${description}</p>
    </div>
    <div class="setting-control">
      ${control}
      <span class="setting-status">${status}</span>
    </div>
  </div>
`;

const SETTINGS_STORAGE_KEY = "blocklauncher.settings";

type StoredSettings = Record<string, string | number | boolean>;

const readSettings = (): StoredSettings => {
  try {
    const raw = localStorage.getItem(SETTINGS_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      throw new Error("Stored settings are not an object.");
    }
    return parsed as StoredSettings;
  } catch (error) {
    console.error("Unable to read Ruby Client settings.", error);
    return {};
  }
};

const writeSettings = (settings: StoredSettings) => {
  try {
    localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(settings));
  } catch (error) {
    console.error("Unable to save Ruby Client settings.", error);
  }
};

const getSetting = <T extends string | number | boolean>(key: string, fallback: T): T => {
  const value = readSettings()[key];
  return typeof value === typeof fallback ? (value as T) : fallback;
};

const setSetting = (key: string, value: string | number | boolean) => {
  const settings = readSettings();
  settings[key] = value;
  writeSettings(settings);
};

const escapeAttribute = (value: string) => escapeHtml(value).replace(/`/g, "&#096;");

const persistedSelect = (
  key: string,
  options: { value: string; label: string }[],
  fallback: string,
) => {
  const selected = getSetting(key, fallback);
  return `<select data-setting="${key}" aria-label="${escapeAttribute(options[0]?.label ?? key)}">
    ${options
      .map(
        (option) =>
          `<option value="${escapeAttribute(option.value)}" ${
            option.value === selected ? "selected" : ""
          }>${escapeHtml(option.label)}</option>`,
      )
      .join("")}
  </select>`;
};

const persistedText = (
  key: string,
  fallback: string,
  placeholder = "",
  type = "text",
) => {
  const validator =
    key === "appearance.consoleFont"
      ? "consoleFont"
      : key === "services.metadataServer"
      ? "url"
      : key === "proxy.host"
        ? "host"
        : /folder|directory|path|executable|tools/i.test(key)
          ? "path"
          : "";
  return `<input
    type="${type}"
    data-setting="${key}"
    ${validator ? `data-validator="${validator}"` : ""}
    value="${escapeAttribute(getSetting(key, fallback))}"
    placeholder="${escapeAttribute(placeholder)}"
    aria-label="${escapeAttribute(key)}"
  />`;
};

const consoleFontControl = () => `
  <div class="console-font-control">
    <input type="search" data-console-font-search placeholder="Search installed fonts..." aria-label="Search installed fonts" />
    <select data-setting="appearance.consoleFont" data-console-font-select aria-label="Console font">
      <option value="Menlo">Menlo</option>
    </select>
  </div>
`;

const launcherFolderControl = (key: string) => `
  <input type="text" data-launcher-folder="${key}" value="" aria-label="${key}" />
  <div class="button-group">
    <button class="path-control" type="button" data-browse-launcher-folder="${key}">Browse</button>
    <button class="path-control" type="button" data-reset-launcher-folder="${key}">Reset to Default</button>
    <button class="path-control" disabled>Open</button>
  </div>
`;

type DownloadDirectorySettings = {
  directory: string;
  is_custom: boolean;
};

const persistedNumber = (
  key: string,
  fallback: number,
  min: number,
  max: number,
) =>
  `<input
    type="number"
    data-setting="${key}"
    data-min="${min}"
    data-max="${max}"
    value="${getSetting(key, fallback)}"
    min="${min}"
    max="${max}"
    aria-label="${escapeAttribute(key)}"
  />`;

const persistedToggle = (key: string, fallback = false) =>
  `<label class="toggle-control">
    <input type="checkbox" data-setting="${key}" ${getSetting(key, fallback) ? "checked" : ""} />
    <span></span>
  </label>`;

const persistedRange = (key: string, fallback: number, min: number, max: number) =>
  `<div class="range-control">
    <input type="range" data-setting="${key}" min="${min}" max="${max}" value="${getSetting(key, fallback)}" />
    <output>${getSetting(key, fallback)}%</output>
  </div>`;

const disabledSelect = (options: string[]) =>
  `<select disabled aria-label="${escapeAttribute(options[0] ?? "Unavailable")}">
    ${options.map((option) => `<option>${escapeHtml(option)}</option>`).join("")}
  </select>`;

const settingsSection = (eyebrow: string, title: string, rows: string[]) => `
  <div class="settings-section">
    <div class="settings-section-header">
      <p class="eyebrow">${eyebrow}</p>
      <h2>${title}</h2>
    </div>
    ${rows.join("")}
  </div>
`;

const accountStatusClass = (status: string) => {
  if (status === "Connected") return "is-connected";
  if (status === "Authentication expired") return "is-expired";
  return "is-error";
};

const renderAccountCard = (account: AccountRecord) => `
  <article class="account-card">
    <div class="account-avatar">
      ${
        account.uuid
          ? `<img src="https://mc-heads.net/avatar/${escapeAttribute(account.uuid)}/64" alt="${escapeAttribute(account.username)} avatar" />`
          : `<span>${escapeHtml(account.username.slice(0, 1).toUpperCase())}</span>`
      }
    </div>
    <div class="account-info">
      <div class="account-name-row">
        <h3>${escapeHtml(account.username)}</h3>
        ${account.is_default ? '<span class="account-default">Default</span>' : ""}
      </div>
      <p class="account-uuid">${account.uuid ? escapeHtml(account.uuid) : "Minecraft UUID unavailable"}</p>
      <span class="account-status ${accountStatusClass(account.status)}">${escapeHtml(account.status)}</span>
      <p class="account-detail">${escapeHtml(account.status_detail)}</p>
    </div>
    <div class="account-actions">
      ${
        !account.is_default
          ? `<button class="secondary-button" type="button" data-account-default="${escapeAttribute(account.id)}">Set default</button>`
          : ""
      }
      <button class="secondary-button" type="button" data-account-refresh="${escapeAttribute(account.id)}">Refresh</button>
      ${
        account.status !== "Connected"
          ? `<button class="secondary-button" type="button" data-account-sign-in>Sign in again</button>`
          : ""
      }
      <button class="delete-button-wide" type="button" data-account-remove="${escapeAttribute(account.id)}">Remove</button>
    </div>
  </article>
`;

const renderAccountManagement = () => `
  ${settingsSection("Microsoft Accounts", "Multiple account management", [
    settingRow(
      "Add Microsoft Account",
      "Sign in in your system browser with Microsoft Authorization Code Flow and PKCE. Xbox authentication and Minecraft entitlement are checked separately.",
      `<button class="primary-button" type="button" data-account-sign-in>Add Microsoft Account</button>`,
      "Secure",
    ),
    settingRow(
      "Microsoft application registration",
      "The registered application uses Client ID a666ee16-848c-4154-9918-d1fafbb537ca and redirect URI http://localhost/callback.",
      `<span class="static-value">Mobile and desktop · PKCE · No secret</span>`,
      "Configuration",
    ),
    settingRow(
      "Account status",
      "Microsoft sign-in does not guarantee Minecraft Java entitlement.",
      `<span class="account-status-message" data-account-status>${escapeHtml(accountStatusMessage || "No authentication attempt has been made.")}</span>`,
      "Status",
    ),
  ])}
  <div class="account-list" id="account-list">
    ${
      accounts.length
        ? accounts.map(renderAccountCard).join("")
        : `
          <div class="empty-state account-empty">
            <h2>No Microsoft accounts connected</h2>
            <p>Add a Microsoft account to use Minecraft Java authentication with Ruby Client.</p>
          </div>
        `
    }
  </div>
`;

const secretSetting = (
  label: string,
  key: string,
  description: string,
  resetLabel?: string,
) => `
  <div class="setting-row secret-setting" data-secret-setting="${key}">
    <div class="setting-copy">
      <h3>${label}</h3>
      <p>${description}</p>
    </div>
    <div class="secret-control">
      <div class="secret-input-row">
        <input type="password" data-secret-input="${key}" placeholder="Not configured" autocomplete="off" />
        <button class="path-control" type="button" data-secret-toggle="${key}">Show</button>
      </div>
      <div class="button-group">
        <button class="path-control" type="button" data-secret-save="${key}">Save</button>
        <button class="path-control" type="button" data-secret-clear="${key}">Clear</button>
        ${
          resetLabel
            ? `<button class="path-control" type="button" data-secret-reset="${key}">${resetLabel}</button>`
            : ""
        }
      </div>
      <span class="secret-status" data-secret-status="${key}">Loading secure storage...</span>
    </div>
  </div>
`;

const toolSetting = (label: string, key: string, description: string) => `
  <div class="setting-row tool-setting" data-tool-key="${key}">
    <div class="setting-copy">
      <h3>${label}</h3>
      <p>${description}</p>
    </div>
    <div class="tool-control">
      ${persistedText(key, "", "Application path")}
      <div class="button-group">
        <button class="path-control" type="button" data-tool-browse="${key}">Browse</button>
        <button class="path-control" type="button" data-tool-test="${key}">Test / Open</button>
        <button class="path-control" type="button" data-tool-clear="${key}">Clear</button>
      </div>
      <span class="tool-status" data-tool-status="${key}">Not configured</span>
    </div>
  </div>
`;

const THEME_TOKEN_NAMES = [
  "--app-background",
  "--panel",
  "--panel-light",
  "--border",
  "--muted",
  "--muted-light",
  "--text",
  "--input-background",
  "--input-text",
  "--input-placeholder",
  "--sidebar-background",
  "--dialog-background",
  "--card-background",
  "--button-background",
  "--button-text",
  "--surface-hover",
  "--accent-soft",
  "--accent-glow",
  "--accent-active",
] as const;

const validThemeColor = (value: string) =>
  /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(value) ||
  /^rgba?\([0-9,.%\s]+\)$/.test(value);

const normalizeConsoleFont = (value: string) => {
  const font = value.trim().replace(/\s+/g, " ");
  if (!font || !/^[A-Za-z0-9][A-Za-z0-9 _-]*$/.test(font)) {
    return "Menlo";
  }
  return font;
};

const applyConsoleTypography = () => {
  const font = normalizeConsoleFont(
    getSetting<string>("appearance.consoleFont", "Menlo"),
  );
  const storedSize = getSetting<number>("appearance.consoleFontSize", 12);
  const size =
    Number.isFinite(storedSize) && storedSize >= 8 && storedSize <= 24
      ? storedSize
      : 12;
  document.documentElement.style.setProperty(
    "--console-font-family",
    `"${font}", Menlo, "SFMono-Regular", Consolas, monospace`,
  );
  document.documentElement.style.setProperty("--console-font-size", `${size}pt`);
};

const clearThemeTokens = () => {
  THEME_TOKEN_NAMES.forEach((name) => document.documentElement.style.removeProperty(name));
};

const applyThemeTokens = (tokens: Record<string, string>) => {
  clearThemeTokens();
  THEME_TOKEN_NAMES.forEach((name) => {
    const value = tokens[name];
    if (value && validThemeColor(value)) {
      document.documentElement.style.setProperty(name, value);
    }
  });
};

const applyTheme = () => {
  const theme = getSetting<string>("appearance.theme", "dark");
  document.documentElement.dataset.theme = theme === "light" ? "light" : "dark";
  const customThemeId = getSetting<string>("appearance.customThemeId", "");
  if (!customThemeId) {
    clearThemeTokens();
    return;
  }
  try {
    const tokens = JSON.parse(
      getSetting<string>("appearance.customThemeTokens", "{}"),
    ) as unknown;
    if (tokens && typeof tokens === "object" && !Array.isArray(tokens)) {
      applyThemeTokens(tokens as Record<string, string>);
    } else {
      clearThemeTokens();
    }
  } catch {
    clearThemeTokens();
  }
};

const normalizeHexColor = (value: string): string | null => {
  const match = value.trim().match(/^#?([0-9a-fA-F]{6})$/);
  return match ? `#${match[1].toUpperCase()}` : null;
};

const hexToRgb = (hex: string) => {
  const normalized = normalizeHexColor(hex);
  if (!normalized) return null;
  return {
    r: Number.parseInt(normalized.slice(1, 3), 16),
    g: Number.parseInt(normalized.slice(3, 5), 16),
    b: Number.parseInt(normalized.slice(5, 7), 16),
  };
};

const mixHex = (hex: string, target: number, amount: number) => {
  const rgb = hexToRgb(hex);
  if (!rgb) return "#E53935";
  const channel = (value: number) =>
    Math.round(value + (target - value) * amount)
      .toString(16)
      .padStart(2, "0");
  return `#${channel(rgb.r)}${channel(rgb.g)}${channel(rgb.b)}`.toUpperCase();
};

const accentContrast = (hex: string) => {
  const rgb = hexToRgb(hex);
  if (!rgb) return "#FFFFFF";
  const linear = (channel: number) => {
    const value = channel / 255;
    return value <= 0.03928
      ? value / 12.92
      : Math.pow((value + 0.055) / 1.055, 2.4);
  };
  const luminance =
    0.2126 * linear(rgb.r) +
    0.7152 * linear(rgb.g) +
    0.0722 * linear(rgb.b);
  return luminance > 0.42 ? "#101311" : "#FFFFFF";
};

const setAccentTokens = (hex: string) => {
  const rgb = hexToRgb(hex);
  if (!rgb) return;
  const root = document.documentElement;
  root.style.setProperty("--accent", hex);
  root.style.setProperty("--accent-rgb", `${rgb.r}, ${rgb.g}, ${rgb.b}`);
  root.style.setProperty("--accent-bright", mixHex(hex, 255, 0.18));
  root.style.setProperty("--accent-soft", `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, 0.13)`);
  root.style.setProperty("--accent-glow", `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, 0.22)`);
  root.style.setProperty("--accent-active", mixHex(hex, 0, 0.72));
  root.style.setProperty("--accent-text", accentContrast(hex));
};

const applyAccent = () => {
  if (rainbowActive) return;
  const selected = normalizeHexColor(
    getSetting<string>("appearance.accentHex", "#E53935"),
  );
  const hex = selected ?? "#E53935";
  const rgb = hexToRgb(hex);
  if (!rgb) return;
  setAccentTokens(hex);
  updateAccentActiveState();
};

const hslToHex = (hue: number, saturation = 78, lightness = 58) => {
  const saturationRatio = saturation / 100;
  const lightnessRatio = lightness / 100;
  const chroma =
    (1 - Math.abs(2 * lightnessRatio - 1)) * saturationRatio;
  const hueSection = (((hue % 360) + 360) % 360) / 60;
  const secondary = chroma * (1 - Math.abs((hueSection % 2) - 1));
  let red = 0;
  let green = 0;
  let blue = 0;
  if (hueSection < 1) [red, green] = [chroma, secondary];
  else if (hueSection < 2) [red, green] = [secondary, chroma];
  else if (hueSection < 3) [green, blue] = [chroma, secondary];
  else if (hueSection < 4) [green, blue] = [secondary, chroma];
  else if (hueSection < 5) [red, blue] = [secondary, chroma];
  else [red, blue] = [chroma, secondary];
  const match = lightnessRatio - chroma / 2;
  const channel = (value: number) =>
    Math.round((value + match) * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${channel(red)}${channel(green)}${channel(blue)}`.toUpperCase();
};

const stopRainbowMode = () => {
  if (rainbowAnimationFrame !== null) {
    cancelAnimationFrame(rainbowAnimationFrame);
    rainbowAnimationFrame = null;
  }
  rainbowActive = false;
  applyAccent();
};

const startRainbowMode = () => {
  if (rainbowActive) return;
  rainbowActive = true;
  const reducedMotion = window.matchMedia(
    "(prefers-reduced-motion: reduce)",
  ).matches;
  if (reducedMotion) {
    setAccentTokens("#A855F7");
    return;
  }
  const startedAt = performance.now();
  const animate = (now: number) => {
    if (!rainbowActive) return;
    const hue = ((now - startedAt) / 8000) * 360;
    setAccentTokens(hslToHex(hue));
    rainbowAnimationFrame = requestAnimationFrame(animate);
  };
  rainbowAnimationFrame = requestAnimationFrame(animate);
};

const bindRainbowLogo = () => {
  const logo = document.querySelector<HTMLElement>("[data-rainbow-logo]");
  logo?.addEventListener("click", () => {
    const now = performance.now();
    if (!rainbowFirstClickAt || now - rainbowFirstClickAt > 2000) {
      rainbowFirstClickAt = now;
      rainbowClickCount = 1;
    } else {
      rainbowClickCount += 1;
    }
    if (rainbowClickCount >= 7) {
      rainbowClickCount = 0;
      rainbowFirstClickAt = 0;
      if (rainbowActive) stopRainbowMode();
      else startRainbowMode();
    }
  });
};

window.addEventListener("pagehide", stopRainbowMode, { once: true });

const readSavedAccents = (): SavedAccentColor[] => {
  try {
    const parsed = JSON.parse(
      getSetting<string>("appearance.savedCustomAccents", "[]"),
    ) as unknown;
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (entry): entry is SavedAccentColor =>
        !!entry &&
        typeof entry === "object" &&
        typeof (entry as SavedAccentColor).id === "string" &&
        typeof (entry as SavedAccentColor).name === "string" &&
        typeof (entry as SavedAccentColor).hex === "string" &&
        normalizeHexColor((entry as SavedAccentColor).hex) !== null,
    );
  } catch {
    return [];
  }
};

const writeSavedAccents = (accents: SavedAccentColor[]) => {
  setSetting("appearance.savedCustomAccents", JSON.stringify(accents));
};

const updateAccentActiveState = () => {
  const kind = getSetting<string>("appearance.accentKind", "preset");
  const id = getSetting<string>("appearance.accentId", "Ruby Red");
  const hex = normalizeHexColor(
    getSetting<string>("appearance.accentHex", "#E53935"),
  );
  document.querySelectorAll<HTMLElement>("[data-accent-swatch]").forEach((swatch) => {
    const active =
      swatch.dataset.accentKind === kind && swatch.dataset.accentId === id;
    swatch.classList.toggle("is-active", active);
    swatch.setAttribute("aria-pressed", active ? "true" : "false");
  });
  document
    .querySelectorAll<HTMLElement>("[data-custom-accent-preview]")
    .forEach((preview) => {
      preview.classList.toggle(
        "is-active",
        kind === "custom" && id === `custom-${hex?.slice(1) ?? "E53935"}`,
      );
    });
};

const selectAccent = (
  hex: string,
  name: string,
  kind: "preset" | "custom",
  id: string,
) => {
  const normalized = normalizeHexColor(hex);
  if (!normalized) return false;
  setSetting("appearance.accentHex", normalized);
  setSetting("appearance.accentName", name);
  setSetting("appearance.accentKind", kind);
  setSetting("appearance.accentId", id);
  applyAccent();
  return true;
};

const loadStoredIconTheme = () => {
  try {
    const iconThemeData = JSON.parse(
      getSetting<string>("appearance.iconThemeData", "{}"),
    ) as unknown;
    if (
      iconThemeData &&
      typeof iconThemeData === "object" &&
      !Array.isArray(iconThemeData)
    ) {
      activeIconTheme = iconThemeData as Record<string, string[]>;
    } else {
      activeIconTheme = null;
    }
  } catch {
    activeIconTheme = null;
  }
};

const validateSettingValue = (
  control: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement,
  value: string | number | boolean,
) => {
  const validator = control.dataset.validator;
  if (!validator || typeof value !== "string") return true;

  if (validator === "path") {
    return value === "" || !/[\0\r\n]/.test(value);
  }
  if (validator === "host") {
    return value === "" || /^[A-Za-z0-9._-]+$/.test(value);
  }
  if (validator === "url") {
    if (!value) return true;
    try {
      const url = new URL(value);
      return url.protocol === "http:" || url.protocol === "https:";
    } catch {
      return false;
    }
  }
  if (validator === "jvmArgs") {
    let inQuotes = false;
    let escaped = false;
    for (const character of value) {
      if (character === "\0") return false;
      if (character === '"' && !escaped) inQuotes = !inQuotes;
      escaped = character === "\\" && !escaped;
      if (character !== "\\") escaped = false;
    }
    return !inQuotes;
  }
  if (validator === "consoleFont") {
    return value === "" || /^[A-Za-z0-9][A-Za-z0-9 _-]*$/.test(value);
  }
  return true;
};

const bindSettingsEvents = () => {
  document.querySelectorAll<HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement>(
    "[data-setting]",
  ).forEach((control) => {
    const eventName = control.matches("select") || control.type === "checkbox" ? "change" : "input";
    control.addEventListener(eventName, () => {
      const key = control.dataset.setting;
      if (!key) return;
      if (key === "downloads.directory") return;
      if (key === "java.jvmArgs") {
        if (!validateSettingValue(control, control.value)) {
          control.setAttribute("aria-invalid", "true");
          const status = control.closest(".setting-row")?.querySelector(".setting-status");
          if (status) status.textContent = "Invalid";
        } else {
          control.removeAttribute("aria-invalid");
          const status = control.closest(".setting-row")?.querySelector(".setting-status");
          if (status) status.textContent = "Unsaved";
        }
        return;
      }

      let value: string | number | boolean;
      if (control.type === "checkbox") {
        value = (control as HTMLInputElement).checked;
      } else if (control.type === "number" || control.type === "range") {
        value = Number(control.value);
        const input = control as HTMLInputElement;
        const min = Number(control.dataset.min ?? input.min);
        const max = Number(control.dataset.max ?? input.max);
        if (!Number.isFinite(value) || value < min || value > max) {
          control.setAttribute("aria-invalid", "true");
          const status = control.closest(".setting-row")?.querySelector(".setting-status");
          if (status) status.textContent = "Invalid";
          return;
        }
      } else {
        value = control.value;
      }

      if (!validateSettingValue(control, value)) {
        control.setAttribute("aria-invalid", "true");
        const status = control.closest(".setting-row")?.querySelector(".setting-status");
        if (status) status.textContent = "Invalid";
        return;
      }

      if (
        key === "java.minRam" &&
        typeof value === "number" &&
        value > getSetting<number>("java.maxRam", 2048)
      ) {
        control.setAttribute("aria-invalid", "true");
        const status = control.closest(".setting-row")?.querySelector(".setting-status");
        if (status) status.textContent = "Invalid";
        return;
      }
      if (
        key === "java.maxRam" &&
        typeof value === "number" &&
        value < getSetting<number>("java.minRam", 512)
      ) {
        control.setAttribute("aria-invalid", "true");
        const status = control.closest(".setting-row")?.querySelector(".setting-status");
        if (status) status.textContent = "Invalid";
        return;
      }

      control.removeAttribute("aria-invalid");
      setSetting(key, value);
      const status = control.closest(".setting-row")?.querySelector(".setting-status");
      if (status) status.textContent = "Saved";
      if (key === "appearance.theme") {
        applyTheme();
        applyAccent();
      }
      if (
        key === "appearance.consoleFont" ||
        key === "appearance.consoleFontSize"
      ) {
        applyConsoleTypography();
      }
      if (control.type === "range") {
        const output = control.parentElement?.querySelector("output");
        if (output) output.textContent = `${value}%`;
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-reset-setting]").forEach((button) => {
    button.addEventListener("click", () => {
      const key = button.dataset.resetSetting;
      const fallback = button.dataset.resetValue ?? "";
      if (!key) return;
      if (key === "java.jvmArgs") return;
      setSetting(key, fallback);
      const target = document.querySelector<HTMLTextAreaElement>(
        `[data-setting="${key}"]`,
      );
      if (target) target.value = fallback;
      const status = button.closest(".setting-row")?.querySelector(".setting-status");
      if (status) status.textContent = "Reset";
    });
  });

  bindToolsEvents();
  bindJavaEvents();
  bindConsoleFontEvents();
  bindAppearanceEvents();
  bindUpdaterEvents();
  bindLauncherFolderEvents();
  bindAdditionalInstanceDirectories();
  bindDownloadDirectoryEvents();
  bindServicesEvents();
  bindProxyEvents();
  void loadAccounts().then(bindAccountsEvents);
};

const bindConsoleFontEvents = () => {
  const select = document.querySelector<HTMLSelectElement>(
    "[data-console-font-select]",
  );
  const search = document.querySelector<HTMLInputElement>(
    "[data-console-font-search]",
  );
  const status = select
    ?.closest(".setting-row")
    ?.querySelector<HTMLElement>(".setting-status");
  if (!select || !search) return;

  const fallbackCandidates = [
    "Menlo",
    "SFMono-Regular",
    "Consolas",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Courier New",
  ];
  let fonts: string[] = [];
  let selectedFont = getSetting<string>("appearance.consoleFont", "Menlo");

  const setStatus = (text: string, error = false) => {
    if (!status) return;
    status.textContent = text;
    status.classList.toggle("is-error", error);
  };

  const renderOptions = () => {
    const query = search.value.trim().toLowerCase();
    const visible = fonts.filter((font) =>
      font.toLowerCase().includes(query),
    );
    const selected = selectedFont;
    select.innerHTML = visible
      .map(
        (font) =>
          `<option value="${escapeAttribute(font)}">${escapeHtml(font)}</option>`,
      )
      .join("");
    if (visible.includes(selected)) {
      select.value = selected;
    } else if (visible.length) {
      select.value = visible[0];
    }
  };

  search.addEventListener("input", renderOptions);
  select.addEventListener("change", () => {
    selectedFont = select.value;
  });
  void invoke<string[]>("list_system_fonts")
    .then((detected) => {
      fonts = [...new Set(detected.map((font) => font.trim()).filter(Boolean))].sort(
        (left, right) =>
          left.toLowerCase().localeCompare(right.toLowerCase()),
      );
      if (!fonts.length) {
        fonts = ["Menlo"];
      }
      const selected = getSetting<string>("appearance.consoleFont", "Menlo");
      const fallback =
        fallbackCandidates.find((font) => fonts.includes(font)) ??
        fonts[0] ??
        "Menlo";
      const current = fonts.includes(selected) ? selected : fallback;
      selectedFont = current;
      if (current !== selected) {
        setSetting("appearance.consoleFont", current);
        applyConsoleTypography();
        setStatus("Fallback selected");
      } else {
        setStatus("Saved");
      }
      select.value = current;
      renderOptions();
      select.value = current;
    })
    .catch((error) => {
      console.error("Unable to enumerate system fonts.", error);
      fonts = ["Menlo"];
      selectedFont = "Menlo";
      setSetting("appearance.consoleFont", "Menlo");
      applyConsoleTypography();
      select.value = "Menlo";
      renderOptions();
      setStatus("Unable to load fonts", true);
    });
};

const renderIconThemePreview = () => {
  const preview = document.querySelector<HTMLElement>(
    "[data-icon-theme-preview]",
  );
  if (!preview) return;
  preview.innerHTML = [
    icon("arrow"),
    icon("plus"),
    icon("cube"),
    icon("clock"),
    icon("settings"),
  ].join("");
};

const bindAppearanceEvents = () => {
  const customSelect = document.querySelector<HTMLSelectElement>(
    "[data-custom-theme-select]",
  );
  const iconSelect = document.querySelector<HTMLSelectElement>(
    "[data-icon-theme-select]",
  );
  const customStatus = document.querySelector<HTMLElement>(
    "[data-custom-theme-status]",
  );
  const iconStatus = document.querySelector<HTMLElement>(
    "[data-icon-theme-status]",
  );
  if (!customSelect || !iconSelect) return;

  const setStatus = (element: HTMLElement | null, text: string, error = false) => {
    if (!element) return;
    element.textContent = text;
    element.classList.toggle("is-error", error);
  };

  const bindAccentEvents = () => {
    const palette = document.querySelector<HTMLElement>(
      "[data-accent-palette]",
    );
    if (!palette) return;

    const status = palette.querySelector<HTMLElement>(
      "[data-accent-status]",
    );
    const picker = palette.querySelector<HTMLInputElement>(
      "[data-custom-accent-picker]",
    );
    const hexInput = palette.querySelector<HTMLInputElement>(
      "[data-custom-accent-hex]",
    );
    const nameInput = palette.querySelector<HTMLInputElement>(
      "[data-custom-accent-name]",
    );
    const preview = palette.querySelector<HTMLElement>(
      "[data-custom-accent-preview]",
    );
    const savedList = palette.querySelector<HTMLElement>(
      "[data-saved-accent-list]",
    );

    const setStatus = (text: string, error = false) => {
      if (!status) return;
      status.textContent = text;
      status.classList.toggle("is-error", error);
    };

    const currentCustomHex = () =>
      normalizeHexColor(hexInput?.value ?? "");

    const updatePreview = () => {
      const hex = currentCustomHex();
      if (!hex) {
        hexInput?.setAttribute("aria-invalid", "true");
        setStatus("Enter a valid six-digit HEX color.", true);
        return false;
      }
      hexInput?.removeAttribute("aria-invalid");
      if (picker) picker.value = hex;
      if (preview) preview.style.background = hex;
      setStatus("Preview ready");
      return true;
    };

    const renderSavedAccents = () => {
      if (!savedList) return;
      const accents = readSavedAccents();
      savedList.innerHTML = accents.length
        ? accents
            .map(
              (accent) => `
                <div class="saved-accent-item">
                  <button type="button" class="accent-swatch" data-accent-swatch data-accent-kind="custom" data-accent-id="${escapeAttribute(accent.id)}" data-accent-hex="${escapeAttribute(accent.hex)}" data-accent-name="${escapeAttribute(accent.name)}" style="--swatch:${escapeAttribute(accent.hex)}" aria-label="${escapeAttribute(accent.name)}" aria-pressed="false"><span class="accent-check" aria-hidden="true">✓</span></button>
                  <span>${escapeHtml(accent.name)}</span>
                  <button type="button" class="saved-accent-delete" data-delete-accent="${escapeAttribute(accent.id)}" aria-label="Delete ${escapeAttribute(accent.name)}">×</button>
                </div>
              `,
            )
            .join("")
        : '<span class="empty-inline">No saved custom colors.</span>';
      updateAccentActiveState();
    };

    palette.querySelectorAll<HTMLButtonElement>("[data-accent-preset]").forEach((button) => {
      button.addEventListener("click", () => {
        const selected = selectAccent(
          button.dataset.accentHex ?? "",
          button.dataset.accentName ?? "Preset",
          "preset",
          button.dataset.accentName ?? "Preset",
        );
        setStatus(selected ? "Saved" : "Unable to apply color.", !selected);
      });
    });

    picker?.addEventListener("input", () => {
      if (hexInput) hexInput.value = picker.value.toUpperCase();
      updatePreview();
    });
    hexInput?.addEventListener("input", updatePreview);
    palette
      .querySelector("[data-preview-custom-accent]")
      ?.addEventListener("click", updatePreview);

    palette
      .querySelector("[data-apply-custom-accent]")
      ?.addEventListener("click", () => {
        const hex = currentCustomHex();
        if (!hex) {
          updatePreview();
          return;
        }
        const name = nameInput?.value.trim() || "Custom color";
        const selected = selectAccent(hex, name, "custom", `custom-${hex.slice(1)}`);
        setStatus(selected ? "Saved" : "Unable to apply color.", !selected);
      });

    palette
      .querySelector("[data-save-custom-accent]")
      ?.addEventListener("click", () => {
        const hex = currentCustomHex();
        const name = nameInput?.value.trim() ?? "";
        if (!hex) {
          updatePreview();
          return;
        }
        if (!name) {
          nameInput?.setAttribute("aria-invalid", "true");
          setStatus("Enter a name for this custom color.", true);
          return;
        }
        nameInput?.removeAttribute("aria-invalid");
        const accents = readSavedAccents();
        const id = `custom-${hex.slice(1)}-${Date.now()}`;
        accents.push({ id, name, hex });
        writeSavedAccents(accents);
        renderSavedAccents();
        setStatus("Saved");
      });

    savedList?.addEventListener("click", (event) => {
      const target = event.target as HTMLElement;
      const deleteButton = target.closest<HTMLButtonElement>(
        "[data-delete-accent]",
      );
      if (deleteButton) {
        const accents = readSavedAccents().filter(
          (accent) => accent.id !== deleteButton.dataset.deleteAccent,
        );
        writeSavedAccents(accents);
        if (
          getSetting<string>("appearance.accentKind", "preset") === "custom" &&
          getSetting("appearance.accentId", "") === deleteButton.dataset.deleteAccent
        ) {
          selectAccent("#E53935", "Ruby Red", "preset", "Ruby Red");
        }
        renderSavedAccents();
        setStatus("Deleted");
        return;
      }
      const swatch = target.closest<HTMLButtonElement>(
        "[data-accent-swatch][data-accent-kind=\"custom\"]",
      );
      if (swatch) {
        const selected = selectAccent(
          swatch.dataset.accentHex ?? "",
          swatch.dataset.accentName ?? "Custom color",
          "custom",
          swatch.dataset.accentId ?? "",
        );
        setStatus(selected ? "Saved" : "Unable to apply color.", !selected);
      }
    });

    palette
      .querySelector("[data-reset-accent]")
      ?.addEventListener("click", () => {
        selectAccent("#E53935", "Ruby Red", "preset", "Ruby Red");
        setStatus("Ruby Red restored");
      });

    renderSavedAccents();
    updatePreview();
  };

  const populate = (
    select: HTMLSelectElement,
    packs: (ThemePackInfo | IconThemeInfo)[],
    selectedId: string,
    builtInLabel: string,
  ) => {
    select.innerHTML = [
      `<option value="">${escapeHtml(builtInLabel)}</option>`,
      ...packs.map(
        (pack) =>
          `<option value="${escapeAttribute(pack.id)}">${escapeHtml(pack.name)}</option>`,
      ),
    ].join("");
    select.value = packs.some((pack) => pack.id === selectedId) ? selectedId : "";
  };

  const loadPacks = async () => {
    try {
      const themes = await invoke<ThemePackInfo[]>("list_appearance_packs", {
        kind: "theme",
      });
      populate(
        customSelect,
        themes,
        getSetting<string>("appearance.customThemeId", ""),
        "Ruby Client (built-in)",
      );
      setStatus(customStatus, "Loaded");
    } catch (error) {
      console.error("Unable to load custom themes.", error);
      setStatus(customStatus, "Unable to load themes", true);
    }
    try {
      const icons = await invoke<IconThemeInfo[]>("list_appearance_packs", {
        kind: "icon",
      });
      populate(
        iconSelect,
        icons,
        getSetting<string>("appearance.iconThemeId", ""),
        "Ruby Client icons (built-in)",
      );
      setStatus(iconStatus, "Loaded");
    } catch (error) {
      console.error("Unable to load icon themes.", error);
      setStatus(iconStatus, "Unable to load icons", true);
    }
  };

  const previewCustomTheme = async () => {
    try {
      if (!customSelect.value) {
        clearThemeTokens();
      } else {
        const pack = await invoke<ThemePackInfo>("get_appearance_pack", {
          kind: "theme",
          id: customSelect.value,
        });
        applyThemeTokens(pack.tokens);
      }
      setStatus(customStatus, "Preview");
    } catch (error) {
      console.error("Unable to preview custom theme.", error);
      setStatus(customStatus, "Preview failed", true);
    }
  };

  const applyCustomTheme = async () => {
    try {
      if (!customSelect.value) {
        setSetting("appearance.customThemeId", "");
        setSetting("appearance.customThemeTokens", "{}");
      } else {
        const pack = await invoke<ThemePackInfo>("get_appearance_pack", {
          kind: "theme",
          id: customSelect.value,
        });
        setSetting("appearance.customThemeId", pack.id);
        setSetting("appearance.customThemeTokens", JSON.stringify(pack.tokens));
      }
      applyTheme();
      applyAccent();
      setStatus(customStatus, "Saved");
    } catch (error) {
      console.error("Unable to apply custom theme.", error);
      setStatus(customStatus, "Apply failed", true);
    }
  };

  const previewIconTheme = async () => {
    try {
      if (!iconSelect.value) {
        activeIconTheme = null;
      } else {
        const pack = await invoke<IconThemeInfo>("get_appearance_pack", {
          kind: "icon",
          id: iconSelect.value,
        });
        activeIconTheme = pack.icons;
      }
      renderIconThemePreview();
      setStatus(iconStatus, "Preview");
    } catch (error) {
      console.error("Unable to preview icon theme.", error);
      setStatus(iconStatus, "Preview failed", true);
    }
  };

  const applyIconTheme = async () => {
    try {
      if (!iconSelect.value) {
        setSetting("appearance.iconThemeId", "");
        setSetting("appearance.iconThemeData", "{}");
        activeIconTheme = null;
      } else {
        const pack = await invoke<IconThemeInfo>("get_appearance_pack", {
          kind: "icon",
          id: iconSelect.value,
        });
        setSetting("appearance.iconThemeId", pack.id);
        setSetting("appearance.iconThemeData", JSON.stringify(pack.icons));
        activeIconTheme = pack.icons;
      }
      navigateTo("settings");
      setStatus(iconStatus, "Saved");
    } catch (error) {
      console.error("Unable to apply icon theme.", error);
      setStatus(iconStatus, "Apply failed", true);
    }
  };

  document.querySelector("[data-install-theme]")?.addEventListener("click", async () => {
    try {
      await invoke("install_appearance_pack", { kind: "theme" });
      await loadPacks();
      setStatus(customStatus, "Installed");
    } catch (error) {
      console.error("Unable to install custom theme.", error);
      setStatus(customStatus, "Install failed", true);
    }
  });
  document.querySelector("[data-preview-theme]")?.addEventListener("click", () => {
    void previewCustomTheme();
  });
  document.querySelector("[data-apply-theme]")?.addEventListener("click", () => {
    void applyCustomTheme();
  });
  document.querySelector("[data-remove-theme]")?.addEventListener("click", async () => {
    if (!customSelect.value) return;
    try {
      await invoke("remove_appearance_pack", {
        kind: "theme",
        id: customSelect.value,
      });
      if (getSetting("appearance.customThemeId", "") === customSelect.value) {
        setSetting("appearance.customThemeId", "");
        setSetting("appearance.customThemeTokens", "{}");
        applyTheme();
        applyAccent();
        loadStoredIconTheme();
      }
      await loadPacks();
      setStatus(customStatus, "Removed");
    } catch (error) {
      console.error("Unable to remove custom theme.", error);
      setStatus(customStatus, "Remove failed", true);
    }
  });
  document.querySelector("[data-install-icon-theme]")?.addEventListener("click", async () => {
    try {
      await invoke("install_appearance_pack", { kind: "icon" });
      await loadPacks();
      setStatus(iconStatus, "Installed");
    } catch (error) {
      console.error("Unable to install icon theme.", error);
      setStatus(iconStatus, "Install failed", true);
    }
  });
  document.querySelector("[data-preview-icon-theme]")?.addEventListener("click", () => {
    void previewIconTheme();
  });
  document.querySelector("[data-apply-icon-theme]")?.addEventListener("click", () => {
    void applyIconTheme();
  });
  document.querySelector("[data-remove-icon-theme]")?.addEventListener("click", async () => {
    if (!iconSelect.value) return;
    try {
      await invoke("remove_appearance_pack", {
        kind: "icon",
        id: iconSelect.value,
      });
      if (getSetting("appearance.iconThemeId", "") === iconSelect.value) {
        setSetting("appearance.iconThemeId", "");
        setSetting("appearance.iconThemeData", "{}");
        activeIconTheme = null;
      }
      await loadPacks();
      renderIconThemePreview();
      setStatus(iconStatus, "Removed");
    } catch (error) {
      console.error("Unable to remove icon theme.", error);
      setStatus(iconStatus, "Remove failed", true);
    }
  });
  document.querySelector("[data-open-theme-folder]")?.addEventListener("click", async () => {
    try {
      await invoke("open_appearance_pack_folder", { kind: "theme" });
    } catch (error) {
      console.error("Unable to open themes folder.", error);
      setStatus(customStatus, "Folder unavailable", true);
    }
  });
  document.querySelector("[data-reload-theme-packs]")?.addEventListener("click", () => {
    void loadPacks();
  });

  void loadPacks();
  renderIconThemePreview();
  bindAccentEvents();
};

const bindJavaEvents = () => {
  const minInput = document.querySelector<HTMLInputElement>(
    '[data-setting="java.minRam"]',
  );
  const maxInput = document.querySelector<HTMLInputElement>(
    '[data-setting="java.maxRam"]',
  );
  const unitSelect = document.querySelector<HTMLSelectElement>(
    '[data-setting="java.memoryUnit"]',
  );
  const executableInput = document.querySelector<HTMLInputElement>(
    '[data-setting="java.executable"]',
  );
  const detectMemory = document.querySelector<HTMLButtonElement>(
    "[data-detect-memory]",
  );
  const browseJava = document.querySelector<HTMLButtonElement>(
    "[data-browse-java]",
  );
  const testJava = document.querySelector<HTMLButtonElement>(
    "[data-test-java]",
  );
  const skipChecks = document.querySelector<HTMLInputElement>(
    '[data-setting="java.skipChecks"]',
  );
  const autoSelect = document.querySelector<HTMLInputElement>(
    '[data-setting="java.autoSelect"]',
  );
  const autoDownload = document.querySelector<HTMLInputElement>(
    '[data-setting="java.autoDownload"]',
  );
  const jvmArgsInput = document.querySelector<HTMLTextAreaElement>(
    '[data-setting="java.jvmArgs"]',
  );
  const resetJvmArgs = document.querySelector<HTMLButtonElement>(
    '[data-reset-setting="java.jvmArgs"]',
  );
  const managedList = document.querySelector<HTMLElement>(
    "[data-managed-runtimes]",
  );
  const managedSelect = document.querySelector<HTMLSelectElement>(
    "[data-managed-runtime-select]",
  );
  const downloadJava = document.querySelector<HTMLButtonElement>(
    "[data-download-java]",
  );
  const removeJava = document.querySelector<HTMLButtonElement>(
    "[data-remove-java]",
  );
  const selectManaged = document.querySelector<HTMLButtonElement>(
    "[data-select-managed-runtime]",
  );
  const runtimeStatus = document.querySelector<HTMLElement>(
    "[data-java-runtime-status]",
  );
  const memoryStatus = document.querySelector<HTMLElement>("[data-memory-status]");
  const javaVersion = document.querySelector<HTMLElement>("[data-java-version]");
  const javaDetails = document.querySelector<HTMLElement>("[data-java-details]");
  if (
    !minInput ||
    !maxInput ||
    !unitSelect ||
    !executableInput ||
    !skipChecks ||
    !autoSelect ||
    !autoDownload ||
    !jvmArgsInput ||
    !resetJvmArgs
  )
    return;

  const displayMemory = () => {
    const gb = unitSelect.value === "GB";
    document.querySelectorAll<HTMLElement>("[data-memory-unit]").forEach((unit) => {
      unit.textContent = gb ? "GB" : "MB";
    });
    minInput.value = gb
      ? (Number(minInput.dataset.memoryMb ?? 512) / 1024).toFixed(2)
      : String(minInput.dataset.memoryMb ?? "512");
    maxInput.value = gb
      ? (Number(maxInput.dataset.memoryMb ?? 2048) / 1024).toFixed(2)
      : String(maxInput.dataset.memoryMb ?? "2048");
    minInput.step = gb ? "0.25" : "128";
    maxInput.step = gb ? "0.25" : "256";
  };

  const setJavaStatus = (text: string) => {
    const status = minInput.closest(".setting-row")?.querySelector<HTMLElement>(
      ".setting-status",
    );
    if (status) status.textContent = text;
  };

  const setJvmStatus = (text: string) => {
    const status = jvmArgsInput
      .closest(".setting-row")
      ?.querySelector<HTMLElement>(".setting-status");
    if (status) status.textContent = text;
  };

  const setResetJvmStatus = (text: string) => {
    const status = resetJvmArgs
      .closest(".setting-row")
      ?.querySelector<HTMLElement>(".setting-status");
    if (status) status.textContent = text;
  };

  const saveConfiguration = async () => {
    const unitGb = unitSelect.value === "GB";
    const minRam = Number(minInput.value);
    const maxRam = Number(maxInput.value);
    const minRamMb = minRam * (unitGb ? 1024 : 1);
    const maxRamMb = maxRam * (unitGb ? 1024 : 1);
    if (
      !Number.isFinite(minRam) ||
      !Number.isFinite(maxRam) ||
      minRamMb < 128 ||
      maxRamMb < minRamMb
    ) {
      minInput.setAttribute("aria-invalid", "true");
      maxInput.setAttribute("aria-invalid", "true");
      setJavaStatus("Invalid");
      return false;
    }
    if (!validateSettingValue(jvmArgsInput, jvmArgsInput.value)) {
      jvmArgsInput.setAttribute("aria-invalid", "true");
      setJvmStatus("Invalid");
      return false;
    }
    minInput.removeAttribute("aria-invalid");
    maxInput.removeAttribute("aria-invalid");
    try {
      const configuration = await invoke<JavaConfiguration>(
        "save_java_configuration",
        {
          minRam,
          maxRam,
          memoryUnit: unitSelect.value,
          executable: executableInput.value.trim(),
          jvmArgs: jvmArgsInput.value,
          skipChecks: skipChecks.checked,
          autoSelect: autoSelect.checked,
          autoDownload: autoDownload.checked,
        },
      );
      minInput.dataset.memoryMb = String(configuration.min_ram_mb);
      maxInput.dataset.memoryMb = String(configuration.max_ram_mb);
      executableInput.value = configuration.executable;
      skipChecks.checked = configuration.skip_checks;
      autoSelect.checked = configuration.auto_select;
      autoDownload.checked = configuration.auto_download;
      jvmArgsInput.value = configuration.jvm_args;
      setSetting("java.jvmArgs", configuration.jvm_args);
      displayMemory();
      setJavaStatus("Saved");
      setJvmStatus("Saved");
      return true;
    } catch (error) {
      console.error("Unable to save Java configuration.", error);
      minInput.setAttribute("aria-invalid", "true");
      maxInput.setAttribute("aria-invalid", "true");
      setJavaStatus("Error");
      setJvmStatus("Error");
      return false;
    }
  };

  void invoke<JavaConfiguration>("get_java_configuration")
    .then((configuration) => {
      minInput.dataset.memoryMb = String(configuration.min_ram_mb);
      maxInput.dataset.memoryMb = String(configuration.max_ram_mb);
      executableInput.value = configuration.executable;
      skipChecks.checked = configuration.skip_checks;
      autoSelect.checked = configuration.auto_select;
      autoDownload.checked = configuration.auto_download;
      jvmArgsInput.value = getSetting("java.jvmArgs", configuration.jvm_args);
      displayMemory();
      void saveConfiguration();
    })
    .catch((error) => {
      console.error("Unable to restore Java configuration.", error);
    });

  minInput.addEventListener("change", () => {
    const unitGb = unitSelect.value === "GB";
    minInput.dataset.memoryMb = String(
      Math.round(Number(minInput.value) * (unitGb ? 1024 : 1)),
    );
    void saveConfiguration();
  });
  maxInput.addEventListener("change", () => {
    const unitGb = unitSelect.value === "GB";
    maxInput.dataset.memoryMb = String(
      Math.round(Number(maxInput.value) * (unitGb ? 1024 : 1)),
    );
    void saveConfiguration();
  });
  unitSelect.addEventListener("change", displayMemory);
  jvmArgsInput.addEventListener("change", () => {
    void saveConfiguration();
  });
  resetJvmArgs.addEventListener("click", async () => {
    if (
      jvmArgsInput.value.trim() !== "" &&
      jvmArgsInput.value !== DEFAULT_JVM_ARGUMENTS &&
      !window.confirm("Reset custom JVM arguments to the Ruby Client default?")
    ) {
      return;
    }
    try {
      const configuration = await invoke<JavaConfiguration>("reset_java_arguments");
      jvmArgsInput.value = configuration.jvm_args;
      setSetting("java.jvmArgs", configuration.jvm_args);
      setJvmStatus("Saved");
      setResetJvmStatus("Saved");
    } catch (error) {
      console.error("Unable to reset JVM arguments.", error);
      setJvmStatus("Error");
      setResetJvmStatus("Error");
    }
  });
  [skipChecks, autoSelect, autoDownload].forEach((toggle) => {
    toggle.addEventListener("change", () => {
      void saveConfiguration();
    });
  });

  detectMemory?.addEventListener("click", async () => {
    if (memoryStatus) memoryStatus.textContent = "Detecting...";
    try {
      const memory = await invoke<SystemMemoryInfo>("detect_system_memory");
      if (memoryStatus) {
        memoryStatus.innerHTML = `
          <strong>Total: ${memory.total_ram_mb} MB · Available: ${memory.available_ram_mb} MB</strong>
          <span>Recommended: ${memory.recommended_min_mb}-${memory.recommended_max_mb} MB</span>
        `;
      }
      if (getSetting("java.warnHighMemory", true)) {
        const maximum = Number(maxInput.dataset.memoryMb ?? 2048);
        if (maximum > memory.available_ram_mb * 0.75) {
          memoryStatus?.insertAdjacentHTML(
            "beforeend",
            `<span>Warning: maximum RAM exceeds 75% of currently available memory.</span>`,
          );
        }
      }
    } catch (error) {
      console.error("Unable to detect system memory.", error);
      if (memoryStatus) memoryStatus.textContent = "Unable to detect system memory.";
    }
  });

  browseJava?.addEventListener("click", async () => {
    try {
      const selected = await invoke<string | null>("pick_java_executable");
      if (selected) {
        executableInput.value = selected;
        await saveConfiguration();
      }
    } catch (error) {
      console.error("Unable to select Java executable.", error);
    }
  });

  const detectJava = async () => {
    if (!executableInput.value.trim()) {
      if (javaVersion) javaVersion.textContent = "Select a Java executable.";
      return;
    }
    try {
      const runtime = await invoke<JavaRuntimeInfo>("detect_java_runtime", {
        executable: executableInput.value,
      });
      if (javaVersion) javaVersion.textContent = runtime.version;
      if (javaDetails) {
        javaDetails.innerHTML = `
          <span>Vendor: ${escapeHtml(runtime.vendor)}</span>
          <small>Architecture: ${escapeHtml(runtime.architecture)}</small>
          <small>Executable: ${escapeHtml(runtime.executable)}</small>
        `;
      }
    } catch (error) {
      console.error("Unable to detect Java runtime.", error);
      if (javaVersion) javaVersion.textContent = "Detection failed";
      if (javaDetails) {
        javaDetails.textContent =
          error instanceof Error ? error.message : String(error);
      }
    }
  };

  testJava?.addEventListener("click", async () => {
    const selected = instances.find(
      (instance) => instance.id === selectedInstanceId,
    );
    let minecraftVersion = selected?.minecraft_version;
    if (!minecraftVersion) {
      try {
        const versions = await invoke<MinecraftVersion[]>("get_minecraft_versions");
        minecraftVersion = versions.find((version) => version.kind === "release")?.id;
      } catch (error) {
        console.error("Unable to determine a Minecraft version.", error);
      }
    }
    if (!minecraftVersion) {
      if (javaVersion) javaVersion.textContent = "No Minecraft version available";
      return;
    }
    try {
      const result = await invoke<JavaCompatibilityResult>(
        "test_java_configuration",
        {
          executable: executableInput.value,
          minecraftVersion,
        },
      );
      if (javaVersion) javaVersion.textContent = result.version;
      if (javaDetails) {
        javaDetails.innerHTML = `
          <span>Vendor: ${escapeHtml(result.vendor)}</span>
          <small>Architecture: ${escapeHtml(result.architecture)}</small>
          <small>Required Java: ${result.required_major}</small>
        `;
      }
      const status = testJava.closest(".setting-row")?.querySelector<HTMLElement>(
        ".setting-status",
      );
      if (status) status.textContent = result.compatible ? "Compatible" : "Incompatible";
      if (javaVersion) {
        javaVersion.textContent = result.message;
      }
    } catch (error) {
      console.error("Unable to test Java configuration.", error);
      if (javaVersion) {
        javaVersion.textContent =
          error instanceof Error ? error.message : String(error);
      }
      const status = testJava.closest(".setting-row")?.querySelector<HTMLElement>(
        ".setting-status",
      );
      if (status) status.textContent = "Error";
    }
  });
  executableInput.addEventListener("change", () => {
    void saveConfiguration();
    void detectJava();
  });

  const refreshManagedRuntimes = async () => {
    if (!managedList || !managedSelect) return;
    try {
      const runtimes = await invoke<ManagedJavaRuntime[]>(
        "list_managed_java_runtimes",
      );
      managedSelect.innerHTML = runtimes.length
        ? runtimes
            .map(
              (runtime) =>
                `<option value="${escapeAttribute(runtime.id)}">${escapeHtml(runtime.name)} — Java ${escapeHtml(runtime.version)}</option>`,
            )
            .join("")
        : '<option value="">No managed runtimes</option>';
      managedList.innerHTML = runtimes.length
        ? runtimes
            .map(
              (runtime) => `
                <div class="managed-java-runtime">
                  <strong>${escapeHtml(runtime.name)}</strong>
                  <span>Java ${escapeHtml(runtime.version)} · ${escapeHtml(runtime.vendor)} · ${escapeHtml(runtime.architecture)}</span>
                  <small>${escapeHtml(runtime.installation_location)}</small>
                  <small>${escapeHtml(runtime.status)}</small>
                </div>
              `,
            )
            .join("")
        : '<div class="empty-inline">No managed runtimes available</div>';
    } catch (error) {
      console.error("Unable to load managed Java runtimes.", error);
      if (runtimeStatus) runtimeStatus.textContent = "Unable to load managed runtimes.";
    }
  };

  void refreshManagedRuntimes();

  downloadJava?.addEventListener("click", async () => {
    if (runtimeStatus) runtimeStatus.textContent = "Finding compatible Mojang runtime...";
    const selected = instances.find(
      (instance) => instance.id === selectedInstanceId,
    );
    let minecraftVersion = selected?.minecraft_version;
    if (!minecraftVersion) {
      const versions = await invoke<MinecraftVersion[]>("get_minecraft_versions");
      minecraftVersion = versions.find((version) => version.kind === "release")?.id;
    }
    if (!minecraftVersion) {
      if (runtimeStatus) runtimeStatus.textContent = "No Minecraft version available.";
      return;
    }
    try {
      const options = await invoke<MojangRuntimeOption[]>(
        "available_mojang_runtimes",
        { minecraftVersion },
      );
      if (runtimeStatus) {
        runtimeStatus.textContent = options.length
          ? `Available: ${options.map((option) => `${option.runtime_name} (Java ${option.major_version})`).join(", ")}`
          : "No compatible Mojang runtime available.";
      }
      if (options.length) {
        const runtime = await invoke<ManagedJavaRuntime>("download_mojang_java", {
          minecraftVersion,
        });
        if (runtimeStatus) runtimeStatus.textContent = `Installed ${runtime.name}`;
        await refreshManagedRuntimes();
      }
    } catch (error) {
      console.error("Unable to download Mojang Java runtime.", error);
      if (runtimeStatus) {
        runtimeStatus.textContent =
          error instanceof Error ? error.message : String(error);
      }
    }
  });

  removeJava?.addEventListener("click", async () => {
    const id = managedSelect?.value;
    if (!id) return;
    try {
      const assignments = await invoke<number>("managed_java_runtime_assignments", {
        id,
      });
      const warning =
        assignments > 0
          ? ` This runtime is assigned to ${assignments} instance${assignments === 1 ? "" : "s"}.`
          : "";
      if (
        !window.confirm(
          `Remove this Ruby Client-managed Java runtime?${warning}`,
        )
      )
        return;
      await invoke("remove_managed_java_runtime", { id });
      await refreshManagedRuntimes();
      if (runtimeStatus) runtimeStatus.textContent = "Managed runtime removed.";
    } catch (error) {
      console.error("Unable to remove managed Java runtime.", error);
      if (runtimeStatus) {
        runtimeStatus.textContent =
          error instanceof Error ? error.message : String(error);
      }
    }
  });

  selectManaged?.addEventListener("click", async () => {
    const id = managedSelect?.value;
    if (!id) return;
    try {
      const configuration = await invoke<JavaConfiguration>(
        "select_managed_java_runtime",
        { id },
      );
      executableInput.value = configuration.executable;
      if (runtimeStatus) runtimeStatus.textContent = "Managed runtime selected.";
      await saveConfiguration();
    } catch (error) {
      console.error("Unable to select managed Java runtime.", error);
      if (runtimeStatus) {
        runtimeStatus.textContent =
          error instanceof Error ? error.message : String(error);
      }
    }
  });

  void listen<JavaDownloadProgress>("java-runtime-download-progress", (event) => {
    if (runtimeStatus) {
      runtimeStatus.textContent = `${event.payload.message} ${event.payload.percent}%`;
    }
  });
};

const bindUpdaterEvents = () => {
  const status = document.querySelector<HTMLElement>("[data-update-status]");
  const button = document.querySelector<HTMLButtonElement>("[data-check-for-updates]");
  if (!status || !button) return;

  const check = async (automatic = false) => {
    status.textContent = automatic ? "Checking automatically..." : "Checking...";
    try {
      const result = await invoke<UpdateCheckResult>("check_for_updates");
      localStorage.setItem("ruby-client.lastUpdateCheck", String(Date.now()));
      status.innerHTML = `
        <strong>${result.update_available ? `Version ${escapeHtml(result.available_version)} is available` : `Ruby Client ${escapeHtml(result.current_version)} is current`}</strong>
        <span>Current: ${escapeHtml(result.current_version)} · Available: ${escapeHtml(result.available_version)}</span>
        <span>${escapeHtml(result.release_name)}</span>
        ${result.release_notes ? `<span>${escapeHtml(result.release_notes.slice(0, 240))}</span>` : ""}
      `;
    } catch (error) {
      console.error("Unable to check for Ruby Client updates.", error);
      status.textContent =
        error instanceof Error ? error.message : String(error);
    }
  };

  button.addEventListener("click", () => {
    void check();
  });

  const autoCheck = getSetting("launcher.autoUpdateCheck", true);
  const frequency = getSetting<string>("launcher.updateFrequency", "weekly");
  const lastCheck = Number(localStorage.getItem("ruby-client.lastUpdateCheck") ?? 0);
  const interval =
    frequency === "daily"
      ? 86_400_000
      : frequency === "monthly"
        ? 2_592_000_000
        : 604_800_000;
  if (autoCheck && (!lastCheck || Date.now() - lastCheck >= interval)) {
    void check(true);
  }
};

const bindLauncherFolderEvents = () => {
  const inputs = document.querySelectorAll<HTMLInputElement>("[data-launcher-folder]");
  if (!inputs.length) return;

  const setStatus = (key: string, text: string, invalid = false) => {
    const input = document.querySelector<HTMLInputElement>(
      `[data-launcher-folder="${key}"]`,
    );
    const status = input?.closest(".setting-row")?.querySelector<HTMLElement>(
      ".setting-status",
    );
    if (status) status.textContent = text;
    input?.setAttribute("aria-invalid", invalid ? "true" : "false");
  };

  const save = async (key: string, directory: string) => {
    setStatus(key, "Saving");
    try {
      const settings = await invoke<LauncherFolderSettings>("save_launcher_folder", {
        key,
        directory,
      });
      const input = document.querySelector<HTMLInputElement>(
        `[data-launcher-folder="${key}"]`,
      );
      if (input) input.value = settings[key as keyof LauncherFolderSettings];
      setStatus(key, "Saved");
    } catch (error) {
      console.error("Unable to save launcher folder.", error);
      setStatus(key, "Error", true);
    }
  };

  void invoke<LauncherFolderSettings>("get_launcher_folders")
    .then((settings) => {
      inputs.forEach((input) => {
        const key = input.dataset.launcherFolder as keyof LauncherFolderSettings;
        input.value = settings[key];
        setStatus(key, "Loaded");
      });
    })
    .catch((error) => {
      console.error("Unable to restore launcher folders.", error);
      inputs.forEach((input) => {
        setStatus(input.dataset.launcherFolder ?? "", "Error", true);
      });
    });

  document
    .querySelectorAll<HTMLButtonElement>("[data-browse-launcher-folder]")
    .forEach((button) => {
      button.addEventListener("click", async () => {
        const key = button.dataset.browseLauncherFolder;
        if (!key) return;
        try {
          const selected = await invoke<string | null>("pick_launcher_folder");
          if (selected) await save(key, selected);
        } catch (error) {
          console.error("Unable to browse for launcher folder.", error);
          setStatus(key, "Error", true);
        }
      });
    });

  document
    .querySelectorAll<HTMLButtonElement>("[data-reset-launcher-folder]")
    .forEach((button) => {
      button.addEventListener("click", async () => {
        const key = button.dataset.resetLauncherFolder;
        if (!key) return;
        setStatus(key, "Resetting");
        try {
          const settings = await invoke<LauncherFolderSettings>("reset_launcher_folder", {
            key,
          });
          const input = document.querySelector<HTMLInputElement>(
            `[data-launcher-folder="${key}"]`,
          );
          if (input) input.value = settings[key as keyof LauncherFolderSettings];
          setStatus(key, "Default");
        } catch (error) {
          console.error("Unable to reset launcher folder.", error);
          setStatus(key, "Error", true);
        }
      });
    });

  inputs.forEach((input) => {
    input.addEventListener("change", () => {
      const key = input.dataset.launcherFolder;
      if (key) void save(key, input.value.trim());
    });
  });
};

const bindAdditionalInstanceDirectories = () => {
  const list = document.querySelector<HTMLElement>("[data-instance-directory-list]");
  const add = document.querySelector<HTMLButtonElement>("[data-add-instance-directory]");
  const status = add?.closest(".setting-row")?.querySelector<HTMLElement>(
    ".setting-status",
  );
  if (!list || !add || !status) return;

  const render = (directories: InstanceDirectoryEntry[]) => {
    list.innerHTML = directories.length
      ? directories
          .map(
            (entry) => `
              <div class="instance-directory-entry">
                <span>${escapeHtml(entry.directory)}</span>
                ${entry.accessible ? "" : '<small>Inaccessible</small>'}
                <button class="path-control" type="button" data-remove-instance-directory="${escapeAttribute(entry.directory)}">Remove</button>
              </div>
            `,
          )
          .join("")
      : '<span>No additional directories</span>';
    list.querySelectorAll<HTMLButtonElement>("[data-remove-instance-directory]").forEach(
      (button) => {
        button.addEventListener("click", async () => {
          const directory = button.dataset.removeInstanceDirectory;
          if (!directory) return;
          try {
            const entries = await invoke<InstanceDirectoryEntry[]>(
              "remove_instance_directory",
              { directory },
            );
            render(entries);
            status.textContent = "Saved";
          } catch (error) {
            console.error("Unable to remove instance directory.", error);
            status.textContent = "Error";
          }
        });
      },
    );
  };

  void invoke<InstanceDirectoryEntry[]>("get_instance_directories")
    .then((directories) => {
      render(directories);
      status.textContent = "Loaded";
    })
    .catch((error) => {
      console.error("Unable to load instance directories.", error);
      status.textContent = "Error";
    });

  add.addEventListener("click", async () => {
    try {
      const selected = await invoke<string | null>("pick_launcher_folder");
      if (!selected) return;
      const directories = await invoke<InstanceDirectoryEntry[]>(
        "add_instance_directory",
        { directory: selected },
      );
      render(directories);
      status.textContent = "Saved";
    } catch (error) {
      console.error("Unable to add instance directory.", error);
      status.textContent =
        error instanceof Error ? error.message : String(error);
    }
  });
};

const bindDownloadDirectoryEvents = () => {
  const input = document.querySelector<HTMLInputElement>("[data-download-directory]");
  const browse = document.querySelector<HTMLButtonElement>("[data-browse-download-directory]");
  const reset = document.querySelector<HTMLButtonElement>("[data-reset-download-directory]");
  const status = input?.closest(".setting-row")?.querySelector<HTMLElement>(".setting-status");
  if (!input || !browse || !reset || !status) return;

  const setStatus = (text: string, invalid = false) => {
    status.textContent = text;
    input.setAttribute("aria-invalid", invalid ? "true" : "false");
  };

  const saveDirectory = async (directory: string) => {
    setStatus("Saving");
    try {
      const settings = await invoke<DownloadDirectorySettings>("save_download_directory", {
        directory,
      });
      input.value = settings.directory;
      setStatus("Saved");
    } catch (error) {
      console.error("Unable to save the download directory.", error);
      setStatus("Error", true);
    }
  };

  void invoke<DownloadDirectorySettings>("get_download_directory")
    .then((settings) => {
      input.value = settings.directory;
      setStatus(settings.is_custom ? "Saved" : "Default");
    })
    .catch((error) => {
      console.error("Unable to restore the download directory.", error);
      setStatus("Error", true);
    });

  browse.addEventListener("click", async () => {
    try {
      const selected = await invoke<string | null>("pick_download_directory");
      if (selected) await saveDirectory(selected);
    } catch (error) {
      console.error("Unable to browse for a download directory.", error);
      setStatus("Error", true);
    }
  });

  input.addEventListener("change", () => {
    void saveDirectory(input.value.trim());
  });

  reset.addEventListener("click", async () => {
    setStatus("Resetting");
    try {
      const settings = await invoke<DownloadDirectorySettings>("reset_download_directory");
      input.value = settings.directory;
      setStatus("Default");
    } catch (error) {
      console.error("Unable to reset the download directory.", error);
      setStatus("Error", true);
    }
  });
};

const setAccountStatus = (message: string, isError = false) => {
  accountStatusMessage = message;
  const status = document.querySelector<HTMLElement>("[data-account-status]");
  if (!status) return;
  status.textContent = message;
  status.classList.toggle("is-error", isError);
};

const updateAccountList = () => {
  const list = document.querySelector<HTMLElement>("#account-list");
  if (!list) return;
  list.innerHTML = accounts.length
    ? accounts.map(renderAccountCard).join("")
    : `
      <div class="empty-state account-empty">
        <h2>No Microsoft accounts connected</h2>
        <p>Add a Microsoft account to use Minecraft Java authentication with Ruby Client.</p>
      </div>
    `;
};

const loadAccounts = async () => {
  try {
    accounts = await invoke<AccountRecord[]>("list_accounts");
    updateAccountList();
  } catch (error) {
    console.error("Unable to load Microsoft accounts.", error);
    setAccountStatus("Unable to load saved Microsoft accounts.", true);
  }
};

const bindAccountsEvents = () => {
  document.querySelectorAll<HTMLButtonElement>("[data-account-sign-in]").forEach((button) => {
    if (button.dataset.accountEventsBound === "true") return;
    button.dataset.accountEventsBound = "true";
    button.addEventListener("click", async () => {
      if (accountAuthenticationInFlight) return;
      accountAuthenticationInFlight = true;
      document.querySelectorAll<HTMLButtonElement>("[data-account-sign-in]").forEach((signInButton) => {
        signInButton.disabled = true;
      });
      setAccountStatus("Microsoft sign-in is in progress...");
      try {
        const account = await invoke<AccountRecord>("start_microsoft_auth");
        const existing = accounts.findIndex((item) => item.id === account.id);
        if (existing >= 0) {
          accounts[existing] = account;
        } else {
          accounts.push(account);
        }
        updateAccountList();
        bindAccountsEvents();
        setAccountStatus(
          account.status === "Connected"
            ? `${account.username} is connected and verified.`
            : `${account.username}: ${account.status_detail}`,
          account.status !== "Connected",
        );
      } catch (error) {
        console.error("Microsoft account sign-in failed.", error);
        setAccountStatus(
          error instanceof Error ? error.message : String(error),
          true,
        );
      } finally {
        accountAuthenticationInFlight = false;
        document.querySelectorAll<HTMLButtonElement>("[data-account-sign-in]").forEach((signInButton) => {
          signInButton.disabled = false;
        });
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-account-default]").forEach((button) => {
    if (button.dataset.accountEventsBound === "true") return;
    button.dataset.accountEventsBound = "true";
    button.addEventListener("click", async () => {
      const id = button.dataset.accountDefault;
      if (!id) return;
      try {
        await invoke<AccountRecord>("set_default_account", { id });
        await loadAccounts();
        bindAccountsEvents();
        setAccountStatus("Default Microsoft account updated.");
      } catch (error) {
        console.error("Unable to set default Microsoft account.", error);
        setAccountStatus("Unable to set the default account.", true);
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-account-refresh]").forEach((button) => {
    if (button.dataset.accountEventsBound === "true") return;
    button.dataset.accountEventsBound = "true";
    button.addEventListener("click", async () => {
      const id = button.dataset.accountRefresh;
      if (!id) return;
      setAccountStatus("Refreshing Microsoft authentication...");
      try {
        const refreshed = await invoke<AccountRecord>("refresh_account", { id });
        await loadAccounts();
        bindAccountsEvents();
        setAccountStatus(
          refreshed.status === "Connected"
            ? "Account authentication refreshed."
            : refreshed.status_detail,
          refreshed.status !== "Connected",
        );
      } catch (error) {
        console.error("Unable to refresh Microsoft account.", error);
        setAccountStatus("Unable to refresh the account.", true);
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-account-remove]").forEach((button) => {
    if (button.dataset.accountEventsBound === "true") return;
    button.dataset.accountEventsBound = "true";
    button.addEventListener("click", async () => {
      const id = button.dataset.accountRemove;
      if (!id || !window.confirm("Remove this Microsoft account and its saved credentials?")) {
        return;
      }
      try {
        await invoke("remove_account", { id });
        await loadAccounts();
        bindAccountsEvents();
        setAccountStatus("Microsoft account removed.");
      } catch (error) {
        console.error("Unable to remove Microsoft account.", error);
        setAccountStatus("Unable to remove the account.", true);
      }
    });
  });
};

const proxyConfig = () => ({
  proxy_type: getSetting<string>("proxy.type", "none"),
  host: getSetting<string>("proxy.host", "127.0.0.1"),
  port: getSetting<number>("proxy.port", 8080),
  authentication: getSetting<boolean>("proxy.authentication", false),
  username: getSetting<string>("proxy.username", ""),
});

const setProxyStatus = (message: string, isError = false) => {
  const status = document.querySelector<HTMLElement>("[data-proxy-status]");
  if (!status) return;
  status.textContent = message;
  status.classList.toggle("is-error", isError);
};

const setActiveProxy = (message: string) => {
  const active = document.querySelector<HTMLElement>("[data-active-proxy]");
  if (active) active.textContent = message;
};

const bindProxyEvents = () => {
  const typeSelect = document.querySelector<HTMLSelectElement>(
    '[data-setting="proxy.type"]',
  );
  const hostInput = document.querySelector<HTMLInputElement>(
    '[data-setting="proxy.host"]',
  );
  const portInput = document.querySelector<HTMLInputElement>(
    '[data-setting="proxy.port"]',
  );
  const authInput = document.querySelector<HTMLInputElement>(
    '[data-setting="proxy.authentication"]',
  );
  const usernameInput = document.querySelector<HTMLInputElement>(
    '[data-setting="proxy.username"]',
  );
  const passwordInput = document.querySelector<HTMLInputElement>(
    "[data-proxy-password]",
  );

  const updateVisibility = () => {
    const custom = typeSelect?.value === "http" || typeSelect?.value === "socks5";
    [hostInput, portInput].forEach((input) => {
      if (!input) return;
      const row = input.closest(".setting-row");
      if (row instanceof HTMLElement) row.hidden = !custom;
    });
    [authInput, usernameInput, passwordInput].forEach((input) => {
      if (!input) return;
      const row = input.closest(".setting-row");
      if (row instanceof HTMLElement) row.hidden = !custom;
    });
  };

  typeSelect?.addEventListener("change", updateVisibility);
  updateVisibility();

  document.querySelector("[data-proxy-password-toggle]")?.addEventListener("click", (event) => {
    const button = event.currentTarget as HTMLButtonElement;
    if (!passwordInput) return;
    passwordInput.type = passwordInput.type === "password" ? "text" : "password";
    button.textContent = passwordInput.type === "password" ? "Show" : "Hide";
  });

  const passwordStatus = document.querySelector<HTMLElement>(
    "[data-proxy-password-status]",
  );
  void invoke<string | null>("get_api_secret", { key: "proxy.password" })
    .then((value) => {
      if (passwordInput) passwordInput.value = value ?? "";
      if (passwordStatus) {
        passwordStatus.textContent = value ? "Configured securely" : "Not configured";
      }
    })
    .catch((error) => {
      console.error("Unable to read proxy password.", error);
      if (passwordStatus) {
        passwordStatus.textContent = "Secure storage unavailable";
        passwordStatus.classList.add("is-error");
      }
    });

  const savePassword = async () => {
    if (!passwordInput) return;
    const value = passwordInput.value.trim();
    if (!value) {
      await invoke("delete_api_secret", { key: "proxy.password" });
      if (passwordStatus) passwordStatus.textContent = "Password cleared";
      return;
    }
    await invoke("save_api_secret", { key: "proxy.password", value });
    if (passwordStatus) passwordStatus.textContent = "Saved securely";
  };

  const applyProxy = async () => {
    const settings = proxyConfig();
    if (settings.proxy_type === "http" || settings.proxy_type === "socks5") {
      if (!settings.host.trim()) throw new Error("Proxy address is required.");
      if (settings.host.includes("/") || settings.host.includes("@") || settings.host.includes(":")) {
        throw new Error("Enter a hostname or IP address without a scheme or port.");
      }
      if (settings.port < 1 || settings.port > 65535) {
        throw new Error("Proxy port must be between 1 and 65535.");
      }
      if (settings.authentication && !settings.username.trim()) {
        throw new Error("Proxy username is required when authentication is enabled.");
      }
      if (settings.authentication && passwordInput?.value.trim()) {
        await savePassword();
      }
      if (settings.authentication && !passwordInput?.value.trim()) {
        const stored = await invoke<string | null>("get_api_secret", {
          key: "proxy.password",
        });
        if (!stored) throw new Error("Proxy password is required for authentication.");
      }
    }
    const active = await invoke<string>("apply_proxy_settings", { settings });
    setActiveProxy(active);
    return active;
  };

  document.querySelector("[data-proxy-apply]")?.addEventListener("click", async () => {
    setProxyStatus("Applying proxy configuration...");
    try {
      const active = await applyProxy();
      setProxyStatus(`Applied · ${active}`);
    } catch (error) {
      console.error("Unable to apply proxy configuration.", error);
      setProxyStatus(
        error instanceof Error ? error.message : String(error),
        true,
      );
    }
  });

  document.querySelector("[data-proxy-test]")?.addEventListener("click", async () => {
    setProxyStatus("Testing proxy connection...");
    try {
      const active = await applyProxy();
      const result = await invoke<ProxyTestResult>("test_proxy_connection");
      setActiveProxy(result.active || active);
      setProxyStatus(
        `Connection succeeded · HTTP ${result.status} · ${result.active}`,
      );
    } catch (error) {
      console.error("Proxy connection test failed.", error);
      setProxyStatus(
        error instanceof Error ? error.message : String(error),
        true,
      );
    }
  });

  document.querySelector("[data-proxy-reset]")?.addEventListener("click", async () => {
    const defaults = {
      "proxy.type": "none",
      "proxy.host": "127.0.0.1",
      "proxy.port": 8080,
      "proxy.authentication": false,
      "proxy.username": "",
    };
    Object.entries(defaults).forEach(([key, value]) => setSetting(key, value));
    if (typeSelect) typeSelect.value = "none";
    if (hostInput) hostInput.value = "127.0.0.1";
    if (portInput) portInput.value = "8080";
    if (authInput) authInput.checked = false;
    if (usernameInput) usernameInput.value = "";
    if (passwordInput) passwordInput.value = "";
    await invoke("delete_api_secret", { key: "proxy.password" });
    updateVisibility();
    try {
      const active = await invoke<string>("apply_proxy_settings", {
        settings: proxyConfig(),
      });
      setActiveProxy(active);
      setProxyStatus("Reset to No Proxy");
    } catch (error) {
      console.error("Unable to reset proxy configuration.", error);
      setProxyStatus("Unable to reset proxy configuration", true);
    }
  });

  void invoke<string>("apply_proxy_settings", { settings: proxyConfig() })
    .then(setActiveProxy)
    .catch((error) => {
      console.error("Unable to load active proxy configuration.", error);
      setActiveProxy("Unavailable");
    });
};

const setServiceStatus = (
  selector: string,
  message: string,
  isError = false,
) => {
  const status = document.querySelector<HTMLElement>(selector);
  if (!status) return;
  status.textContent = message;
  status.classList.toggle("is-error", isError);
};

const setSecretStatus = (key: string, message: string, isError = false) => {
  setServiceStatus(`[data-secret-status="${key}"]`, message, isError);
};

const bindServicesEvents = () => {
  document.querySelectorAll<HTMLInputElement>("[data-secret-input]").forEach((input) => {
    const key = input.dataset.secretInput;
    if (!key) return;
    void invoke<string | null>("get_api_secret", { key }).then((value) => {
      input.value = value ?? "";
      setSecretStatus(key, value ? "Configured securely" : "Not configured");
    }).catch((error) => {
      console.error("Unable to read secure API configuration.", error);
      setSecretStatus(key, "Secure storage unavailable", true);
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-secret-toggle]").forEach((button) => {
    button.addEventListener("click", () => {
      const key = button.dataset.secretToggle;
      const input = document.querySelector<HTMLInputElement>(
        `[data-secret-input="${key}"]`,
      );
      if (!input) return;
      input.type = input.type === "password" ? "text" : "password";
      button.textContent = input.type === "password" ? "Show" : "Hide";
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-secret-save]").forEach((button) => {
    button.addEventListener("click", async () => {
      const key = button.dataset.secretSave;
      const input = document.querySelector<HTMLInputElement>(
        `[data-secret-input="${key}"]`,
      );
      if (!key || !input) return;
      const value = input.value.trim();
      if (!value) {
        setSecretStatus(key, "Enter a value before saving", true);
        return;
      }
      setSecretStatus(key, "Saving securely...");
      try {
        await invoke("save_api_secret", { key, value });
        setSecretStatus(key, "Saved securely");
      } catch (error) {
        console.error("Unable to save secure API configuration.", error);
        setSecretStatus(key, "Unable to save securely", true);
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-secret-clear]").forEach((button) => {
    button.addEventListener("click", async () => {
      const key = button.dataset.secretClear;
      if (!key) return;
      try {
        await invoke("delete_api_secret", { key });
        const input = document.querySelector<HTMLInputElement>(
          `[data-secret-input="${key}"]`,
        );
        if (input) input.value = "";
        setSecretStatus(key, "Cleared");
      } catch (error) {
        console.error("Unable to clear secure API configuration.", error);
        setSecretStatus(key, "Unable to clear secure storage", true);
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-secret-reset]").forEach((button) => {
    button.addEventListener("click", async () => {
      const key = button.dataset.secretReset;
      if (!key) return;
      try {
        await invoke("delete_api_secret", { key });
        const input = document.querySelector<HTMLInputElement>(
          `[data-secret-input="${key}"]`,
        );
        if (input) input.value = "";
        setSecretStatus(key, "Launcher default restored");
      } catch (error) {
        console.error("Unable to reset secure API configuration.", error);
        setSecretStatus(key, "Unable to reset secure storage", true);
      }
    });
  });

  document.querySelector("[data-metadata-test]")?.addEventListener("click", async () => {
    const input = document.querySelector<HTMLInputElement>(
      '[data-setting="services.metadataServer"]',
    );
    const url = input?.value.trim() ?? "";
    if (!url) {
      setServiceStatus("[data-metadata-status]", "Enter a metadata URL", true);
      return;
    }
    setServiceStatus("[data-metadata-status]", "Testing connection...");
    try {
      const result = await invoke<MetadataTestResult>("test_metadata_server", { url });
      setServiceStatus(
        "[data-metadata-status]",
        `Connected · HTTP ${result.status} · ${result.versions} versions`,
      );
    } catch (error) {
      console.error("Metadata server test failed.", error);
      setServiceStatus(
        "[data-metadata-status]",
        error instanceof Error ? error.message : String(error),
        true,
      );
    }
  });

  document.querySelector("[data-metadata-reset]")?.addEventListener("click", () => {
    const defaultUrl =
      "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
    const input = document.querySelector<HTMLInputElement>(
      '[data-setting="services.metadataServer"]',
    );
    if (input) input.value = defaultUrl;
    setSetting("services.metadataServer", defaultUrl);
    setServiceStatus("[data-metadata-status]", "Official metadata source restored");
  });

  document.querySelector("[data-upload-logs]")?.addEventListener("click", async () => {
    const uploadService = getSetting<string>("services.logUpload", "none");
    if (uploadService !== "hastebin") {
      setServiceStatus(
        "[data-upload-status]",
        "Choose Hastebin in Log upload service first",
        true,
      );
      return;
    }
    setServiceStatus("[data-upload-status]", "Preparing launcher logs...");
    try {
      const entries = await invoke<LogEntry[]>("get_log_entries", {
        source: "launcher",
        instanceId: null,
      });
      if (!entries.length) {
        setServiceStatus("[data-upload-status]", "No launcher logs to upload", true);
        return;
      }
      const content = entries
        .map(
          (entry) =>
            `${formatLogTimestamp(entry.timestamp)} ${entry.level} ${entry.message}`,
        )
        .join("\n");
      const url = await invoke<string>("upload_logs", { content });
      setServiceStatus("[data-upload-status]", `Uploaded · ${url}`);
    } catch (error) {
      console.error("Unable to upload launcher logs.", error);
      setServiceStatus(
        "[data-upload-status]",
        error instanceof Error ? error.message : String(error),
        true,
      );
    }
  });

  const userAgentInput = document.querySelector<HTMLInputElement>(
    '[data-setting="services.userAgent"]',
  );
  const updateUserAgentPreview = () => {
    const value = userAgentInput?.value || "Ruby Client/$LAUNCHER_VER";
    const preview = document.querySelector<HTMLElement>(
      "[data-user-agent-preview]",
    );
    if (preview) preview.textContent = value.replace("$LAUNCHER_VER", "0.1");
  };
  userAgentInput?.addEventListener("input", updateUserAgentPreview);
  document.querySelector("[data-user-agent-reset]")?.addEventListener("click", () => {
    const defaultValue = "Ruby Client/$LAUNCHER_VER";
    if (userAgentInput) userAgentInput.value = defaultValue;
    setSetting("services.userAgent", defaultValue);
    updateUserAgentPreview();
  });
  updateUserAgentPreview();
};

const setToolStatus = (key: string, message: string, isError = false) => {
  const status = document.querySelector<HTMLElement>(
    `[data-tool-status="${key}"]`,
  );
  if (!status) return;
  status.textContent = message;
  status.classList.toggle("is-error", isError);
};

const validateTool = async (key: string, path: string) => {
  if (!path.trim()) {
    setToolStatus(key, "Not configured");
    return;
  }
  try {
    const result = await invoke<ToolValidation>("validate_tool_path_command", {
      path,
    });
    if (!result.exists) {
      setToolStatus(key, "Application not found", true);
    } else if (!result.executable) {
      setToolStatus(key, "Path exists but is not executable", true);
    } else {
      const kind =
        result.kind === "app-bundle"
          ? "macOS application bundle"
          : "Executable file";
      setToolStatus(key, `Found · ${kind}`);
    }
  } catch (error) {
    console.error("Unable to validate external application.", error);
    setToolStatus(key, "Unable to validate application path", true);
  }
};

const bindToolsEvents = () => {
  document.querySelectorAll<HTMLInputElement>('[data-setting^="tools."]').forEach((input) => {
    const key = input.dataset.setting;
    if (!key) return;
    input.addEventListener("blur", () => {
      setSetting(key, input.value);
      void validateTool(key, input.value);
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-tool-browse]").forEach((button) => {
    button.addEventListener("click", async () => {
      const key = button.dataset.toolBrowse;
      if (!key) return;
      setToolStatus(key, "Opening file picker...");
      try {
        const path = await invoke<string | null>("pick_tool_path");
        if (!path) {
          setToolStatus(key, "File selection cancelled");
          return;
        }
        const input = document.querySelector<HTMLInputElement>(
          `[data-setting="${key}"]`,
        );
        if (input) input.value = path;
        setSetting(key, path);
        await validateTool(key, path);
      } catch (error) {
        console.error("Unable to select external application.", error);
        setToolStatus(key, "Unable to open file picker", true);
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-tool-test]").forEach((button) => {
    button.addEventListener("click", async () => {
      const key = button.dataset.toolTest;
      if (!key) return;
      const input = document.querySelector<HTMLInputElement>(
        `[data-setting="${key}"]`,
      );
      const path = input?.value.trim() ?? "";
      if (!path) {
        setToolStatus(key, "Configure an application path first", true);
        return;
      }
      setToolStatus(key, "Checking application...");
      try {
        await invoke("launch_tool", { path });
        setToolStatus(key, "Application launched");
      } catch (error) {
        console.error("Unable to launch external application.", error);
        setToolStatus(
          key,
          error instanceof Error ? error.message : String(error),
          true,
        );
      }
    });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-tool-clear]").forEach((button) => {
    button.addEventListener("click", () => {
      const key = button.dataset.toolClear;
      if (!key) return;
      const input = document.querySelector<HTMLInputElement>(
        `[data-setting="${key}"]`,
      );
      if (input) input.value = "";
      setSetting(key, "");
      setToolStatus(key, "Configuration cleared");
    });
  });

  document.querySelectorAll<HTMLInputElement>('[data-setting^="tools."]').forEach((input) => {
    const key = input.dataset.setting;
    if (key) void validateTool(key, input.value);
  });
};

applyTheme();
applyAccent();
applyConsoleTypography();
bindRainbowLogo();

type EnvironmentVariable = {
  name: string;
  value: string;
};

const readEnvironmentVariables = (): EnvironmentVariable[] => {
  try {
    const raw = getSetting("play.environmentVariables", "[]");
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) throw new Error("Environment variables are not an array.");
    return parsed.filter(
      (entry): entry is EnvironmentVariable =>
        !!entry &&
        typeof entry === "object" &&
        typeof (entry as EnvironmentVariable).name === "string" &&
        typeof (entry as EnvironmentVariable).value === "string",
    );
  } catch (error) {
    console.error("Unable to read Ruby Client environment variables.", error);
    return [];
  }
};

const writeEnvironmentVariables = (variables: EnvironmentVariable[]) => {
  setSetting("play.environmentVariables", JSON.stringify(variables));
};

function renderEnvironmentVariables() {
  const variables = readEnvironmentVariables();
  const rows = variables
    .map(
      (variable, index) => `
        <div class="environment-row">
          <input
            type="text"
            data-env-name="${index}"
            value="${escapeAttribute(variable.name)}"
            placeholder="VARIABLE_NAME"
            aria-label="Environment variable name"
          />
          <input
            type="text"
            data-env-value="${index}"
            value="${escapeAttribute(variable.value)}"
            placeholder="Value"
            aria-label="Environment variable value"
          />
          <button type="button" data-remove-env="${index}" aria-label="Remove environment variable">×</button>
        </div>
      `,
    )
    .join("");

  return `${rows}<button class="secondary-button" type="button" data-add-env>+ Add variable</button>`;
}

const bindEnvironmentEvents = () => {
  const editor = document.querySelector<HTMLElement>("#environment-editor");
  if (!editor) return;

  editor.querySelector<HTMLButtonElement>("[data-add-env]")?.addEventListener("click", () => {
    const variables = readEnvironmentVariables();
    variables.push({ name: "VARIABLE", value: "" });
    writeEnvironmentVariables(variables);
    editor.innerHTML = renderEnvironmentVariables();
    bindEnvironmentEvents();
  });

  editor.querySelectorAll<HTMLButtonElement>("[data-remove-env]").forEach((button) => {
    button.addEventListener("click", () => {
      const index = Number(button.dataset.removeEnv);
      const variables = readEnvironmentVariables();
      if (!Number.isInteger(index) || index < 0 || index >= variables.length) return;
      variables.splice(index, 1);
      writeEnvironmentVariables(variables);
      editor.innerHTML = renderEnvironmentVariables();
      bindEnvironmentEvents();
    });
  });

  editor
    .querySelectorAll<HTMLInputElement>("[data-env-name], [data-env-value]")
    .forEach((input) => {
      input.addEventListener("input", () => {
        const index = Number(input.dataset.envName ?? input.dataset.envValue);
        const variables = readEnvironmentVariables();
        if (!Number.isInteger(index) || !variables[index]) return;

        if (input.dataset.envName !== undefined) {
          const validName = /^[A-Za-z_][A-Za-z0-9_]*$/.test(input.value);
          input.setAttribute("aria-invalid", validName ? "false" : "true");
          if (!validName) {
            const status = input.closest(".setting-row")?.querySelector(".setting-status");
            if (status) status.textContent = "Invalid";
            return;
          }
          variables[index].name = input.value;
        } else {
          variables[index].value = input.value;
        }

        input.removeAttribute("aria-invalid");
        writeEnvironmentVariables(variables);
        const status = input.closest(".setting-row")?.querySelector(".setting-status");
        if (status) status.textContent = "Saved";
      });
    });
};

const settingsContent: Record<SettingsCategory, () => string> = {
  appearance: () => `
    ${settingsSection("Themes", "Color and icon themes", [
      settingRow(
        "Color theme",
        "Choose the Ruby Client color theme.",
        persistedSelect(
          "appearance.theme",
          [
            { value: "dark", label: "Dark" },
            { value: "light", label: "Light" },
          ],
          "dark",
        ),
        "Saved",
      ),
      settingRow(
        "Accent color",
        "Choose a preset or create a custom Ruby Client accent.",
        accentPaletteControl(),
        "Saved",
      ),
      settingRow(
        "Custom theme",
        "Load a custom theme pack.",
        `<div class="theme-pack-control"><select data-custom-theme-select aria-label="Custom theme"><option value="">Ruby Client (built-in)</option></select><div class="button-group"><button class="path-control" type="button" data-install-theme>Install</button><button class="path-control" type="button" data-preview-theme>Preview</button><button class="path-control" type="button" data-apply-theme>Apply</button><button class="path-control" type="button" data-remove-theme>Remove</button></div><span class="theme-pack-status" data-custom-theme-status>Loading...</span></div>`,
        "Saved",
      ),
      settingRow(
        "Icon theme",
        "Choose the icon set used by the launcher.",
        `<div class="theme-pack-control"><select data-icon-theme-select aria-label="Icon theme"><option value="">Ruby Client icons (built-in)</option></select><div class="icon-theme-preview" data-icon-theme-preview></div><div class="button-group"><button class="path-control" type="button" data-install-icon-theme>Install</button><button class="path-control" type="button" data-preview-icon-theme>Preview</button><button class="path-control" type="button" data-apply-icon-theme>Apply</button><button class="path-control" type="button" data-remove-icon-theme>Remove</button></div><span class="theme-pack-status" data-icon-theme-status>Loading...</span></div>`,
        "Saved",
      ),
      settingRow(
        "Theme folders",
        "Open theme folders or reload available theme packs.",
        `<div class="button-group"><button class="path-control" type="button" data-open-theme-folder>Open themes folder</button><button class="path-control" type="button" data-reload-theme-packs>Reload themes</button></div>`,
        "Ready",
      ),
    ])}
    ${settingsSection("Language", "Translations and regional settings", [
      settingRow(
        "Language",
        "Only translations included with Ruby Client are listed.",
        disabledSelect(["English — 100%"]),
        "English",
      ),
      settingRow(
        "Use system regional settings",
        "Use regional formatting from the operating system.",
        persistedToggle("appearance.systemRegion", false),
        "Saved",
      ),
      settingRow(
        "Translation contribution",
        "Translation tools and contribution information will be added with additional languages.",
        `<span class="static-value">English is currently available</span>`,
        "Information",
      ),
    ])}
    ${settingsSection("Launcher Mascot", "Optional original Ruby Client artwork", [
      settingRow(
        "Enable mascot",
        "Show an optional mascot widget over the launcher background.",
        persistedToggle("appearance.mascotEnabled", false),
        "Saved",
      ),
      settingRow(
        "Mascot pack",
        "Select an installed mascot pack.",
        disabledSelect(["Ruby Client mascot — Coming soon"]),
      ),
      settingRow(
        "Mascot opacity",
        "Adjust mascot visibility.",
        persistedRange("appearance.mascotOpacity", 80, 10, 100),
        "Saved",
      ),
      settingRow(
        "Mascot scaling",
        "Choose how the mascot is scaled.",
        disabledSelect(["Auto", "Small", "Medium", "Large"]),
      ),
      settingRow(
        "Mascot preview",
        "Preview the selected mascot pack.",
        `<div class="mascot-preview" aria-label="Original Ruby Client mascot preview"><span></span></div>`,
        "Preview",
      ),
      settingRow(
        "Mascot folders",
        "Open the mascot folder or reload installed mascot packs.",
        `<div class="button-group"><button class="path-control" disabled>Open mascot folder</button><button class="path-control" disabled>Reload packs</button></div>`,
      ),
    ])}
    ${settingsSection("Console Appearance", "Log and console typography", [
      settingRow(
        "Console font",
        "Choose the font used for launcher and Minecraft logs.",
        consoleFontControl(),
        "Saved",
      ),
      settingRow(
        "Console font size",
        "Set the console font size in points.",
        persistedNumber("appearance.consoleFontSize", 12, 8, 24),
        "Saved",
      ),
      settingRow(
        "Font preview",
        "Preview the selected console font.",
        `<div class="font-preview" data-console-font-preview>
          <div class="font-preview-line"><span>18:42:10</span><span class="font-preview-level info">INFO</span><span>Ruby Client started.</span></div>
          <div class="font-preview-line"><span>18:42:11</span><span class="font-preview-level warn">WARN</span><span>Using fallback Java runtime.</span></div>
          <div class="font-preview-line"><span>18:42:12</span><span class="font-preview-level error">ERROR</span><span>Unable to connect to Mojang.</span></div>
        </div>`,
        "Preview",
      ),
    ])}
  `,
  java: () => `
    ${settingsSection("Memory", "RAM allocation and safety", [
      settingRow(
        "Minimum RAM",
        "Set the minimum RAM assigned to Minecraft.",
        `<div class="number-control"><input type="number" data-setting="java.minRam" data-memory-mb="512" min="128" step="128" value="512" aria-label="java.minRam" /><span data-memory-unit>MB</span></div>`,
        "Saved",
      ),
      settingRow(
        "Maximum RAM",
        "Set the maximum RAM assigned to Minecraft.",
        `<div class="number-control"><input type="number" data-setting="java.maxRam" data-memory-mb="2048" min="256" step="256" value="2048" aria-label="java.maxRam" /><span data-memory-unit>MB</span></div>`,
        "Saved",
      ),
      settingRow(
        "Memory display unit",
        "Display configured memory in MB or GB.",
        persistedSelect(
          "java.memoryUnit",
          [
            { value: "MB", label: "MB" },
            { value: "GB", label: "GB" },
          ],
          "MB",
        ),
        "Saved",
      ),
      settingRow(
        "Detect available system memory",
        "Read the amount of RAM available on this system.",
        `<div class="memory-detection"><button class="path-control" type="button" data-detect-memory>Detect memory</button><div class="empty-inline" data-memory-status>Not detected</div></div>`,
      ),
      settingRow(
        "Warn about unusually high memory",
        "Show a warning when configured RAM is likely too high.",
        persistedToggle("java.warnHighMemory", true),
        "Saved",
      ),
    ])}
    ${settingsSection("Java Runtime", "Executable and compatibility", [
      settingRow(
        "Java executable",
        "Choose the Java executable used for Minecraft.",
        `<div class="java-executable-control"><input type="text" data-setting="java.executable" value="" placeholder="/path/to/java" aria-label="java.executable" /><button class="path-control" type="button" data-browse-java>Browse</button></div>`,
        "Saved",
      ),
      settingRow(
        "Detected Java version",
        "Detect the selected Java runtime version.",
        `<div class="info-control"><span data-java-version>Not detected</span><small>Java version</small></div>`,
      ),
      settingRow(
        "Java vendor and architecture",
        "Display vendor and architecture details for the selected runtime.",
        `<div class="info-control" data-java-details><span>Vendor: unavailable</span><small>Architecture: unavailable</small></div>`,
      ),
      settingRow(
        "Test Java configuration",
        "Run a compatibility test with the selected Java executable.",
        `<button class="path-control" type="button" data-test-java>Test configuration</button>`,
      ),
      settingRow(
        "Skip Java compatibility checks",
        "Allow Minecraft to start without compatibility checks.",
        persistedToggle("java.skipChecks", false),
        "Saved",
      ),
      settingRow(
        "Automatically select suitable Java",
        "Choose a compatible Java runtime for each Minecraft version.",
        persistedToggle("java.autoSelect", true),
        "Saved",
      ),
      settingRow(
        "Automatically download Mojang Java",
        "Download required Mojang runtimes when supported.",
        persistedToggle("java.autoDownload", false),
        "Saved",
      ),
    ])}
    ${settingsSection("Java Management", "Managed runtime installations", [
      settingRow(
        "Managed Java installations",
        "List downloaded and managed Java runtimes.",
        `<div class="managed-java-control"><div data-managed-runtimes class="empty-inline">Loading managed runtimes...</div><select data-managed-runtime-select aria-label="Managed Java runtime"><option value="">No managed runtimes</option></select><div class="button-group"><button class="path-control" type="button" data-select-managed-runtime>Use selected runtime</button><button class="path-control" type="button" data-remove-java>Remove runtime</button></div><div class="empty-inline" data-java-runtime-status>Not checked</div></div>`,
      ),
      settingRow(
        "Download Java runtime",
        "Download a supported Java runtime.",
        `<button class="path-control" type="button" data-download-java>Download Java</button>`,
      ),
      settingRow(
        "Remove managed runtime",
        "Remove a managed Java installation.",
        `<span class="empty-inline">Select a managed runtime above to remove it.</span>`,
      ),
    ])}
    ${settingsSection("Java Arguments", "Custom JVM configuration", [
      settingRow(
        "Custom JVM arguments",
        "Additional arguments passed to Java. Incorrect values may prevent Minecraft from starting.",
        `<textarea class="argument-input" data-setting="java.jvmArgs" data-validator="jvmArgs" placeholder="-XX:+UseG1GC">${escapeAttribute(getSetting("java.jvmArgs", "-XX:+UseG1GC"))}</textarea>`,
        "Saved",
      ),
      settingRow(
        "Reset arguments",
        "Restore the default JVM arguments.",
        `<button class="path-control" data-reset-setting="java.jvmArgs" data-reset-value="-XX:+UseG1GC">Reset to default</button>`,
        "Reset",
      ),
    ])}
  `,
  launcher: () => `
    ${settingsSection("User Interface", "Instance sorting and navigation", [
      settingRow(
        "Instance sorting",
        "Choose how instances are ordered in Play.",
        persistedSelect(
          "launcher.instanceSort",
          [
            { value: "name", label: "Name" },
            { value: "lastPlayed", label: "Last launched" },
            { value: "playtime", label: "Total time played" },
          ],
          "name",
        ),
        "Saved",
      ),
      settingRow(
        "Instance renaming",
        "Choose how instance folders are renamed.",
        persistedSelect(
          "launcher.rename",
          [
            { value: "ask", label: "Ask what to do" },
            { value: "folder", label: "Always rename folder" },
            { value: "never", label: "Never rename folder" },
          ],
          "ask",
        ),
        "Saved",
      ),
      settingRow(
        "Replace toolbar with menu bar",
        "Use a menu bar instead of the toolbar.",
        persistedToggle("launcher.menuBar", false),
        "Saved",
      ),
      settingRow(
        "Open instance editor on double-click",
        "Open instance configuration when an instance is double-clicked.",
        persistedToggle("launcher.doubleClickEditor", false),
        "Saved",
      ),
    ])}
    ${settingsSection("Updater", "Launcher update checks", [
      settingRow(
        "Automatic update checking",
        "Check for updates without installing them automatically.",
        persistedToggle("launcher.autoUpdateCheck", true),
        "Saved",
      ),
      settingRow(
        "Update-check frequency",
        "Choose how often Ruby Client checks for updates.",
        persistedSelect(
          "launcher.updateFrequency",
          [
            { value: "daily", label: "Daily" },
            { value: "weekly", label: "Weekly" },
            { value: "monthly", label: "Monthly" },
          ],
          "weekly",
        ),
        "Saved",
      ),
      settingRow(
        "Check for updates",
        "Check manually for a new Ruby Client release.",
        `<div class="update-check-control"><button class="path-control" type="button" data-check-for-updates>Check now</button><div data-update-status class="empty-inline">Not checked</div></div>`,
        "Current",
      ),
    ])}
    ${settingsSection("Folder Management", "Launcher storage locations", [
      settingRow(
        "Instances folder",
        "Location used for Minecraft instances.",
        launcherFolderControl("instances"),
        "Loading",
      ),
      settingRow(
        "Instance templates",
        "Location used for instance templates.",
        launcherFolderControl("templates"),
        "Loading",
      ),
      settingRow(
        "Instance icons",
        "Location used for instance icon files.",
        launcherFolderControl("icons"),
        "Loading",
      ),
      settingRow(
        "Mods folder",
        "Location used for downloaded mods.",
        launcherFolderControl("mods"),
        "Loading",
      ),
      settingRow(
        "Automatically downloaded Java",
        "Location used for managed Java runtimes.",
        launcherFolderControl("java"),
        "Loading",
      ),
      settingRow(
        "Skins folder",
        "Location used for Minecraft skins.",
        launcherFolderControl("skins"),
        "Loading",
      ),
      settingRow(
        "Downloads folder",
        "Location used for launcher downloads.",
        launcherFolderControl("downloads"),
        "Loading",
      ),
      settingRow(
        "Additional instance folders",
        "Add or remove additional instance directories.",
        `<div class="additional-instance-directories"><div class="button-group"><button class="path-control" type="button" data-add-instance-directory>Add directory</button></div><div data-instance-directory-list class="empty-inline">Loading...</div></div>`,
        "Loading",
      ),
    ])}
    ${settingsSection("Mods and Modpacks", "Mod handling and update preferences", [
      settingRow(
        "Check subfolders for blocked mods",
        "Search nested folders for blocked mods.",
        persistedToggle("launcher.checkBlockedSubfolders", true),
        "Saved",
      ),
      settingRow(
        "Blocked mod behavior",
        "Move blocked mods instead of copying them.",
        persistedSelect(
          "launcher.blockedModBehavior",
          [
            { value: "move", label: "Move blocked mods" },
            { value: "copy", label: "Copy blocked mods" },
          ],
          "move",
        ),
        "Saved",
      ),
      settingRow(
        "Track mod metadata",
        "Keep mod metadata for update and dependency information.",
        persistedToggle("launcher.trackModMetadata", true),
        "Saved",
      ),
      settingRow(
        "Install mod dependencies",
        "Automatically install required mod dependencies.",
        persistedToggle("launcher.installDependencies", true),
        "Saved",
      ),
      settingRow(
        "Detect mod incompatibilities",
        "Display incompatible mods when they are detected.",
        persistedToggle("launcher.detectIncompatibilities", true),
        "Saved",
      ),
      settingRow(
        "Suggest instance updates",
        "Suggest updating an existing instance during modpack installation.",
        persistedToggle("launcher.suggestUpdates", true),
        "Saved",
      ),
      settingRow(
        "Mod update channel",
        "Choose which release channels are offered for mod updates.",
        persistedSelect(
          "launcher.modUpdateChannel",
          [
            { value: "release", label: "Release" },
            { value: "prerelease", label: "Release + prerelease" },
          ],
          "release",
        ),
        "Saved",
      ),
    ])}
    ${settingsSection("Instance Creation", "New installation defaults", [
      settingRow(
        "Download game files during creation",
        "Download required Minecraft files when an instance is created.",
        persistedToggle("launcher.downloadOnCreate", true),
        "Saved",
      ),
      settingRow(
        "Default creation behavior",
        "Choose whether new instances use launcher defaults or ask.",
        persistedSelect(
          "launcher.creationBehavior",
          [
            { value: "defaults", label: "Use launcher defaults" },
            { value: "ask", label: "Ask for each instance" },
          ],
          "defaults",
        ),
        "Saved",
      ),
    ])}
    ${settingsSection("Console", "Console visibility and log history", [
      settingRow(
        "Console appearance",
        "Choose when the console window appears.",
        persistedSelect(
          "launcher.consoleMode",
          [
            { value: "launch", label: "When Minecraft launches" },
            { value: "crash", label: "When Minecraft crashes" },
            { value: "never", label: "Never" },
          ],
          "crash",
        ),
        "Saved",
      ),
      settingRow(
        "Show console on launch",
        "Open the console when Minecraft starts.",
        persistedToggle("launcher.consoleOnLaunch", false),
        "Saved",
      ),
      settingRow(
        "Show console on crash",
        "Open the console when Minecraft crashes.",
        persistedToggle("launcher.consoleOnCrash", true),
        "Saved",
      ),
      settingRow(
        "Hide console on exit",
        "Close the console when Minecraft exits.",
        persistedToggle("launcher.consoleHideOnExit", true),
        "Saved",
      ),
      settingRow(
        "Log command output",
        "Record pre-launch and post-exit command output.",
        persistedToggle("launcher.logCommandOutput", true),
        "Saved",
      ),
      settingRow(
        "Maximum log history",
        "Limit stored log lines.",
        persistedNumber("launcher.logHistory", 5000, 100, 100000),
        "Saved",
      ),
      settingRow(
        "Stop logging at history limit",
        "Stop writing logs when the history limit is reached.",
        persistedToggle("launcher.stopAtLogLimit", true),
        "Saved",
      ),
    ])}
    ${settingsSection("Tasks and Network", "Safe concurrency and retry limits", [
      settingRow(
        "Concurrent task limit",
        "Maximum number of launcher tasks running together.",
        persistedNumber("launcher.concurrentTasks", 4, 1, 16),
        "Saved",
      ),
      settingRow(
        "Network retry limit",
        "Number of retries for failed network requests.",
        persistedNumber("launcher.networkRetries", 3, 0, 10),
        "Saved",
      ),
      settingRow(
        "HTTP timeout",
        "Network request timeout in seconds.",
        persistedNumber("launcher.httpTimeout", 30, 5, 300),
        "Saved",
      ),
    ])}
  `,
  downloads: () => `
    ${settingsSection("Download Location", "Minecraft and launcher files", [
      settingRow(
        "Default download directory",
        "Location used for Minecraft and launcher downloads.",
        `<input type="text" data-download-directory value="" placeholder="Default download directory" aria-label="downloads.directory" /><div class="button-group"><button class="path-control" type="button" data-browse-download-directory>Browse</button><button class="path-control" type="button" data-reset-download-directory>Reset to Default</button><button class="path-control" disabled>Open</button></div>`,
        "Loading",
      ),
    ])}
    ${settingsSection("Queue and Progress", "Download activity", [
      settingRow(
        "Download queue",
        "View queued downloads.",
        `<div class="empty-inline">No downloads queued</div>`,
      ),
      settingRow(
        "Download progress",
        "View current download progress.",
        `<div class="empty-inline">No active downloads</div>`,
      ),
    ])}
    ${settingsSection("Download Behavior", "Concurrency and error handling", [
      settingRow(
        "Concurrent download preference",
        "Choose how many downloads may run together.",
        persistedSelect(
          "downloads.concurrent",
          [
            { value: "1", label: "1 download" },
            { value: "2", label: "2 downloads" },
            { value: "3", label: "3 downloads" },
          ],
          "3",
        ),
        "Saved",
      ),
      settingRow(
        "Network retry behavior",
        "Choose how failed downloads are retried.",
        persistedSelect(
          "downloads.retryBehavior",
          [
            { value: "automatic", label: "Automatic retry" },
            { value: "ask", label: "Ask before retry" },
          ],
          "automatic",
        ),
        "Saved",
      ),
      settingRow(
        "Download timeout",
        "Timeout for each download request.",
        `<div class="number-control">${persistedNumber("downloads.timeout", 30, 5, 300)}<span>seconds</span></div>`,
        "Saved",
      ),
      settingRow(
        "Download error handling",
        "Choose how download errors are presented.",
        persistedSelect(
          "downloads.errorHandling",
          [
            { value: "continue", label: "Continue queue" },
            { value: "pause", label: "Pause queue" },
          ],
          "continue",
        ),
        "Saved",
      ),
    ])}
  `,
  accounts: () => `
    ${renderAccountManagement()}
  `,
  proxy: () => `
    ${settingsSection("Proxy Type", "Ruby Client network routing", [
      settingRow(
        "Proxy type",
        "Choose how Ruby Client connects to network services. This does not route Minecraft multiplayer traffic.",
        persistedSelect(
          "proxy.type",
          [
            { value: "system", label: "System Default" },
            { value: "none", label: "No Proxy" },
            { value: "http", label: "HTTP" },
            { value: "socks5", label: "SOCKS5" },
          ],
          "none",
        ),
        "Saved",
      ),
      settingRow(
        "Currently active",
        "The proxy configuration currently used by Ruby Client.",
        `<span class="active-proxy" data-active-proxy>Loading active configuration...</span>`,
        "Status",
      ),
    ])}
    ${settingsSection("Address and Port", "Custom proxy server", [
      settingRow(
        "Proxy address / hostname",
        "Enter a hostname or IP address without a scheme or port.",
        persistedText("proxy.host", "127.0.0.1", "127.0.0.1"),
        "Saved",
      ),
      settingRow(
        "Proxy port",
        "Enter a port between 1 and 65535.",
        persistedNumber("proxy.port", 8080, 1, 65535),
        "Saved",
      ),
    ])}
    ${settingsSection("Authentication", "Optional proxy credentials", [
      settingRow(
        "Enable authentication",
        "Only enable this when the proxy server requires credentials.",
        persistedToggle("proxy.authentication", false),
        "Saved",
      ),
      settingRow(
        "Username",
        "Proxy authentication username.",
        persistedText("proxy.username", "", "Username"),
        "Saved",
      ),
      settingRow(
        "Password",
        "Password stored securely in the macOS Keychain.",
        `<div class="secret-control">
          <div class="secret-input-row">
            <input type="password" data-proxy-password placeholder="Not configured" autocomplete="off" />
            <button class="path-control" type="button" data-proxy-password-toggle>Show</button>
          </div>
          <span class="secret-status" data-proxy-password-status>Loading secure storage...</span>
        </div>`,
        "Secure",
      ),
    ])}
    ${settingsSection("Proxy Controls", "Apply and test the configuration", [
      settingRow(
        "Connection test",
        "Test the currently configured proxy with a Mojang metadata request.",
        `<div class="button-group"><button class="primary-button" type="button" data-proxy-test>Test Connection</button><button class="secondary-button" type="button" data-proxy-apply>Apply</button><button class="secondary-button" type="button" data-proxy-reset>Reset to Default</button></div><span class="service-status" data-proxy-status>Not tested</span>`,
        "Control",
      ),
    ])}
  `,
  services: () => `
    ${settingsSection("Services", "Log upload and metadata", [
      settingRow(
        "Log upload service",
        "Choose the service used for explicit log uploads. Uploads never happen automatically.",
        persistedSelect(
          "services.logUpload",
          [
            { value: "none", label: "Disabled" },
            { value: "hastebin", label: "Hastebin" },
          ],
          "none",
        ),
        "Saved",
      ),
      settingRow(
        "Upload launcher logs",
        "Upload the current launcher log only when you explicitly request it.",
        `<div class="button-group"><button class="path-control" type="button" data-upload-logs>Upload logs</button><span class="service-status" data-upload-status>Not uploaded</span></div>`,
        "Explicit",
      ),
      settingRow(
        "Metadata server URL",
        "Custom metadata servers can affect Minecraft version and loader metadata.",
        `<div class="service-control">${persistedText(
          "services.metadataServer",
          "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
          "https://example.com/version_manifest.json",
        )}<div class="button-group"><button class="path-control" type="button" data-metadata-test>Test connection</button><button class="path-control" type="button" data-metadata-reset>Reset to default</button></div><span class="service-status" data-metadata-status>Not tested</span></div>`,
        "Saved",
      ),
    ])}
    ${settingsSection("API Keys", "Secure credential configuration", [
      secretSetting(
        "Microsoft authentication client ID",
        "services.microsoftClientId",
        "Custom Microsoft OAuth client ID. Ruby Client uses secure system storage.",
        "Reset to launcher default",
      ),
      secretSetting(
        "CurseForge API key",
        "services.curseforgeApiKey",
        "CurseForge Core API key. The key is masked and stored securely.",
      ),
    ])}
    ${settingsSection("Miscellaneous", "Network identification", [
      settingRow(
        "Custom User-Agent",
        "Use $LAUNCHER_VER to insert the current launcher version.",
        `<div class="service-control">${persistedText(
          "services.userAgent",
          "Ruby Client/$LAUNCHER_VER",
        )}<div class="button-group"><button class="path-control" type="button" data-user-agent-reset>Reset to default</button></div><span class="service-status" data-user-agent-preview>Ruby Client/0.1</span></div>`,
        "Saved",
      ),
    ])}
  `,
  tools: () => `
    ${settingsSection("External Tools", "Optional applications", [
      toolSetting(
        "JProfiler",
        "tools.jprofiler",
        "Optional path to JProfiler. macOS .app bundles and executable files are supported.",
      ),
      toolSetting(
        "JVisualVM",
        "tools.jvisualvm",
        "Optional path to JVisualVM. macOS .app bundles and executable files are supported.",
      ),
      toolSetting(
        "MCEdit",
        "tools.mcedit",
        "Optional path to MCEdit. macOS .app bundles and executable files are supported.",
      ),
      toolSetting(
        "External text editor",
        "tools.editor",
        "Optional text editor used for configuration files.",
      ),
    ])}
  `,
  about: () => `
    <div class="about-card">
      <div class="about-mark" aria-hidden="true"><span></span><span></span><span></span><span></span></div>
      <div>
        <p class="eyebrow">Ruby Client</p>
        <h2>Version 0.1.0</h2>
        <p>A modern Minecraft Java Edition launcher in active development.</p>
      </div>
    </div>
    ${settingRow(
      "Developer",
      "Created by mrcoderboi.",
      `<span class="static-value">mrcoderboi</span>`,
      "Credit",
    )}
    ${settingRow(
      "Credits",
      "Ruby Client is developed with original artwork and open-source technology.",
      `<span class="static-value">Original Ruby Client design</span>`,
      "Information",
    )}
    ${settingRow(
      "Open-source licenses",
      "License information for bundled open-source components.",
      `<button class="path-control" disabled>View licenses</button>`,
    )}
  `,
};

const accentPaletteControl = () => `
  <div class="accent-palette-control" data-accent-palette>
    <div class="accent-preset-section">
      <span class="accent-section-label">Preset colors</span>
      <div class="accent-preset-grid">
        ${ACCENT_PRESETS.map(
          (preset) => `
            <button type="button" class="accent-swatch" data-accent-swatch data-accent-preset data-accent-kind="preset" data-accent-id="${escapeAttribute(preset.name)}" data-accent-name="${escapeAttribute(preset.name)}" data-accent-hex="${preset.hex}" style="--swatch:${preset.hex}" aria-label="${escapeAttribute(preset.name)}" aria-pressed="false">
              <span class="accent-check" aria-hidden="true">✓</span>
            </button>
          `,
        ).join("")}
      </div>
    </div>
    <div class="accent-custom-section">
      <span class="accent-section-label">Custom color</span>
      <div class="accent-custom-controls">
        <label class="accent-color-picker" aria-label="Choose custom accent color">
          <input type="color" data-custom-accent-picker value="#E53935" />
          <span data-custom-accent-preview aria-hidden="true"></span>
        </label>
        <input type="text" data-custom-accent-hex value="#E53935" maxlength="7" placeholder="#E53935" aria-label="Custom accent HEX" />
        <input type="text" data-custom-accent-name maxlength="32" placeholder="Color name" aria-label="Custom accent name" />
      </div>
      <div class="button-group">
        <button type="button" class="path-control" data-preview-custom-accent>Preview</button>
        <button type="button" class="path-control" data-apply-custom-accent>Apply</button>
        <button type="button" class="path-control" data-save-custom-accent>Save</button>
        <button type="button" class="path-control" data-reset-accent>Ruby Red</button>
      </div>
      <span class="accent-status" data-accent-status>Ready</span>
    </div>
    <div class="accent-saved-section">
      <span class="accent-section-label">Saved custom colors</span>
      <div class="saved-accent-list" data-saved-accent-list></div>
    </div>
  </div>
`;

const settingsTitles: Record<SettingsCategory, { title: string; description: string }> = {
  appearance: {
    title: "Appearance",
    description: "Customize the look and scale of the Ruby Client interface.",
  },
  java: {
    title: "Java",
    description: "Manage Java runtimes used by Minecraft.",
  },
  launcher: {
    title: "Launcher",
    description: "Configure launcher behavior, folders, mods, console and network tasks.",
  },
  downloads: {
    title: "Downloads",
    description: "Manage download locations and preferences.",
  },
  accounts: {
    title: "Accounts",
    description: "Manage Microsoft account authentication.",
  },
  proxy: {
    title: "Proxy",
    description: "Configure HTTP or SOCKS proxy connections.",
  },
  services: {
    title: "Services & APIs",
    description: "Configure advanced services and secure API integrations.",
  },
  tools: {
    title: "Tools",
    description: "Configure optional external applications.",
  },
  about: {
    title: "About",
    description: "Version and development information.",
  },
};

const renderSettings = () => `
  <div class="settings-layout">
    <aside class="settings-sidebar" aria-label="Settings categories">
      <div class="settings-sidebar-header">
        <p class="eyebrow">Preferences</p>
        <h2>Settings</h2>
      </div>
      <nav class="settings-nav">
        ${settingsCategories
          .map(
            (category) => `
              <button class="settings-nav-item ${
                category.id === settingsCategory ? "is-active" : ""
              }" type="button" data-settings-category="${category.id}">
                ${category.label}
              </button>
            `,
          )
          .join("")}
      </nav>
    </aside>
    <section class="settings-content-panel" id="settings-content-panel">
      <div class="settings-content" id="settings-content">
        ${renderSettingsCategory(settingsCategory)}
      </div>
    </section>
  </div>
`;

function renderSettingsCategory(category: SettingsCategory) {
  const details = settingsTitles[category];
  return `
    <header class="settings-header">
      <p class="eyebrow">Settings</p>
      <h1>${details.title}</h1>
      <p>${details.description}</p>
    </header>
    <section class="settings-card">
      ${settingsContent[category]()}
    </section>
  `;
}

const escapeHtml = (value: string) =>
  value.replace(/[&<>"']/g, (character) => {
    const entities: Record<string, string> = {
      "&": "&amp;",
      "<": "&lt;",
      ">": "&gt;",
      '"': "&quot;",
      "'": "&#039;",
    };
    return entities[character];
  });

const mainContent = document.querySelector<HTMLElement>("#main-content");
const navButtons = document.querySelectorAll<HTMLButtonElement>(".nav-item");

const setLogStatus = (message: string, isError = false) => {
  const status = document.querySelector<HTMLElement>("#log-status");
  if (!status) return;
  status.textContent = message;
  status.classList.toggle("is-error", isError);
};

const clearConsoleSession = () => {
  logEntries = [];
  renderLogOutput();
};

const loadCrashReports = async () => {
  if (!selectedLogInstanceId) {
    crashReports = [];
    renderCrashReports();
    return;
  }
  try {
    crashReports = await invoke<CrashReportSummary[]>("get_crash_reports", {
      id: selectedLogInstanceId,
    });
    renderCrashReports();
  } catch (error) {
    console.error("Unable to load crash reports.", error);
    crashReports = [];
    renderCrashReports();
  }
};

const bindLogsEvents = () => {
  const sourceSelect = document.querySelector<HTMLSelectElement>("#log-source-select");
  const instanceSelect = document.querySelector<HTMLSelectElement>("#log-instance-select");
  const searchInput = document.querySelector<HTMLInputElement>("#log-search-input");
  const levelSelect = document.querySelector<HTMLSelectElement>("#log-level-select");

  sourceSelect?.addEventListener("change", () => {
    logSource = sourceSelect.value === "instance" ? "instance" : "launcher";
    if (logSource === "instance" && !selectedLogInstanceId && instances.length) {
      selectedLogInstanceId = instances[0].id;
    }
    navigateTo("logs");
  });

  instanceSelect?.addEventListener("change", () => {
    selectedLogInstanceId = instanceSelect.value || null;
    clearConsoleSession();
    void loadCrashReports();
  });

  searchInput?.addEventListener("input", () => {
    logSearch = searchInput.value;
    renderLogOutput();
  });

  levelSelect?.addEventListener("change", () => {
    logLevelFilter = levelSelect.value;
    renderLogOutput();
  });

  document.querySelector("#log-scroll-toggle")?.addEventListener("click", () => {
    logAutoScroll = !logAutoScroll;
    const button = document.querySelector<HTMLButtonElement>("#log-scroll-toggle");
    if (button) button.textContent = logAutoScroll ? "Pause auto-scroll" : "Resume auto-scroll";
    renderLogOutput();
  });

  document.querySelector("#log-clear-button")?.addEventListener("click", async () => {
    try {
      await invoke("clear_log_entries", {
        source: logSource,
        instanceId: logSource === "instance" ? selectedLogInstanceId : null,
      });
      logEntries = [];
      renderLogOutput();
      setLogStatus("Log display cleared.");
    } catch (error) {
      console.error("Unable to clear log entries.", error);
      setLogStatus("Unable to clear the selected log.", true);
    }
  });

  document.querySelector("#log-copy-button")?.addEventListener("click", async () => {
    const content = logEntries
      .map(
        (entry) =>
          `${formatLogTimestamp(entry.timestamp)} ${entry.level} ${entry.message}`,
      )
      .join("\n");
    try {
      await navigator.clipboard.writeText(content);
      setLogStatus("Logs copied to the clipboard.");
    } catch (error) {
      console.error("Unable to copy logs.", error);
      setLogStatus("Unable to copy logs.", true);
    }
  });

  document.querySelector("#log-save-button")?.addEventListener("click", async () => {
    const content = logEntries
      .map(
        (entry) =>
          `${formatLogTimestamp(entry.timestamp)} ${entry.level} ${entry.message}`,
      )
      .join("\n");
    try {
      const path = await invoke<string>("save_log_entries", {
        source: logSource,
        content,
      });
      setLogStatus(`Logs saved to ${path}`);
    } catch (error) {
      console.error("Unable to save logs.", error);
      setLogStatus("Unable to save logs.", true);
    }
  });

  document.querySelector("#open-crash-folder-button")?.addEventListener("click", async () => {
    if (!selectedLogInstanceId) return;
    try {
      await invoke("open_crash_report_folder", { id: selectedLogInstanceId });
      setLogStatus("Crash report folder opened.");
    } catch (error) {
      console.error("Unable to open crash report folder.", error);
      setLogStatus("Unable to open the crash report folder.", true);
    }
  });

  clearConsoleSession();
  void loadCrashReports();
};

void listen<LogEntry>("blocklauncher-log", (event) => {
  const entry = event.payload;
  const matchesSource =
    (logSource === "launcher" && entry.source === "launcher") ||
    (logSource === "instance" &&
      entry.source === "instance" &&
      entry.instance_id === selectedLogInstanceId);
  if (!matchesSource || !document.querySelector("#log-output")) return;
  logEntries.push(entry);
  renderLogOutput();
}).catch((error) => {
  console.error("Unable to listen for live log output.", error);
});

const loadInstances = async () => {
  try {
    instances = await invoke<Instance[]>("list_instances");
    if (!selectedLogInstanceId && instances.length) {
      selectedLogInstanceId = instances[0].id;
    }
  } catch (error) {
    console.error("Unable to load Minecraft instances.", error);
  }
};

const setPlayStatus = (message: string, isError = false) => {
  const status = document.querySelector<HTMLElement>("#play-status");
  if (!status) return;
  status.textContent = message;
  status.classList.toggle("is-error", isError);
};

const updateWizardSummary = () => {
  const form = document.querySelector<HTMLFormElement>("#instance-form");
  const summary = document.querySelector<HTMLElement>("#installation-summary");
  if (!form || !summary) return;
  const data = new FormData(form);
  const name = String(data.get("name") ?? "").trim();
  const version = String(data.get("minecraft_version") ?? "");
  const loader = String(data.get("loader") ?? "vanilla");
  const loaderVersion = String(data.get("loader_version") ?? "");
  const loaderLabel = loader === "vanilla" ? "Vanilla" : loader;
  summary.innerHTML = `
    <strong>${escapeHtml(name || "Unnamed instance")}</strong>
    <span>Minecraft ${escapeHtml(version || "Not selected")}</span>
    <span>${escapeHtml(loaderLabel)}${loaderVersion ? ` ${escapeHtml(loaderVersion)}` : ""}</span>
  `;
};

const loadMinecraftVersions = async () => {
  const select = document.querySelector<HTMLSelectElement>("#minecraft-version-select");
  if (!select) return;
  select.disabled = true;
  select.innerHTML = '<option value="">Loading versions...</option>';
  try {
    const versions = await invoke<MinecraftVersion[]>("get_minecraft_versions");
    select.innerHTML = versions
      .map(
        (version) =>
          `<option value="${escapeAttribute(version.id)}">${escapeHtml(version.id)} — ${
            version.kind === "snapshot" ? "Snapshot" : "Release"
          }</option>`,
      )
      .join("");
    select.disabled = false;
    updateWizardSummary();
  } catch (error) {
    console.error("Unable to load Minecraft versions.", error);
    select.innerHTML = '<option value="">Versions unavailable</option>';
    const status = document.querySelector<HTMLElement>("#wizard-status");
    if (status) status.textContent = "Unable to load Minecraft versions. Check your network connection.";
  }
};

const loadLoaderVersions = async () => {
  const loaderSelect = document.querySelector<HTMLSelectElement>("#loader-select");
  const versionSelect = document.querySelector<HTMLSelectElement>("#loader-version-select");
  const minecraftSelect = document.querySelector<HTMLSelectElement>("#minecraft-version-select");
  if (!loaderSelect || !versionSelect || !minecraftSelect) return;

  const loader = loaderSelect.value;
  const minecraftVersion = minecraftSelect.value;
  if (loader === "vanilla" || !minecraftVersion) {
    versionSelect.disabled = true;
    versionSelect.innerHTML = '<option value="">Vanilla has no loader version</option>';
    updateWizardSummary();
    return;
  }

  versionSelect.disabled = true;
  versionSelect.innerHTML = '<option value="">Loading compatible loaders...</option>';
  try {
    const versions = await invoke<string[]>("get_loader_versions", {
      minecraftVersion,
      loader,
    });
    versionSelect.innerHTML = versions.length
      ? versions
          .map(
            (version) =>
              `<option value="${escapeAttribute(version)}">${escapeHtml(version)}</option>`,
          )
          .join("")
      : '<option value="">No compatible loader versions</option>';
    versionSelect.disabled = versions.length === 0;
    updateWizardSummary();
  } catch (error) {
    console.error("Unable to load loader versions.", error);
    versionSelect.innerHTML = '<option value="">Loader versions unavailable</option>';
    const status = document.querySelector<HTMLElement>("#wizard-status");
    if (status) status.textContent = "Unable to load compatible loader versions.";
  }
};

const bindPlayEvents = () => {
  const wizard = document.querySelector<HTMLDialogElement>("#instance-wizard");
  const editor = document.querySelector<HTMLDialogElement>("#instance-editor-dialog");
  const editorName = document.querySelector<HTMLInputElement>("#instance-editor-name");
  const editorStatus = document.querySelector<HTMLElement>("#instance-editor-status");
  let editingInstanceId: string | null = null;
  const openWizard = () => {
    wizard?.showModal();
    void loadMinecraftVersions();
  };
  const openInstanceEditor = (id: string) => {
    const instance = instances.find((item) => item.id === id);
    if (!instance || !editor || !editorName) return;
    editingInstanceId = id;
    editorName.value = instance.name;
    if (editorStatus) editorStatus.textContent = "";
    editor.showModal();
  };
  document.querySelector("#add-instance-button")?.addEventListener("click", openWizard);
  document.querySelector("#empty-add-instance-button")?.addEventListener("click", openWizard);
  document.querySelector("#wizard-close")?.addEventListener("click", () => wizard?.close());
  document.querySelector("#wizard-cancel")?.addEventListener("click", () => wizard?.close());

  document.querySelectorAll<HTMLElement>("[data-instance-id]").forEach((card) => {
    card.addEventListener("click", () => {
      selectedInstanceId = card.dataset.instanceId ?? null;
      navigateTo("play");
    });
    card.addEventListener("dblclick", () => {
      if (getSetting("launcher.doubleClickEditor", false)) {
        openInstanceEditor(card.dataset.instanceId ?? "");
      }
    });
    card.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        selectedInstanceId = card.dataset.instanceId ?? null;
        navigateTo("play");
      }
    });

  });

  document.querySelector("#instance-editor-close")?.addEventListener("click", () => editor?.close());
  document.querySelector("#instance-editor-cancel")?.addEventListener("click", () => editor?.close());
  document.querySelector("#instance-editor-form")?.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (!editingInstanceId || !editorName) return;
    const name = editorName.value.trim();
    if (!name) {
      if (editorStatus) editorStatus.textContent = "Instance name is required.";
      return;
    }
    const renameBehavior = getSetting<string>("launcher.rename", "ask");
    const renameFolder =
      renameBehavior === "folder" ||
      (renameBehavior === "ask" &&
        window.confirm("Rename the instance folder as well as its display name?"));
    try {
      const renamed = await invoke<Instance>("rename_instance", {
        id: editingInstanceId,
        name,
        renameFolder,
      });
      instances = instances.map((instance) =>
        instance.id === editingInstanceId ? renamed : instance,
      );
      selectedInstanceId = renamed.id;
      editor?.close();
      navigateTo("play");
    } catch (error) {
      console.error("Unable to rename instance.", error);
      if (editorStatus) {
        editorStatus.textContent =
          error instanceof Error ? error.message : String(error);
      }
    }
  });

  document.querySelector("[data-edit-instance]")?.addEventListener("click", (event) => {
    const id = (event.currentTarget as HTMLElement).dataset.editInstance;
    if (id) openInstanceEditor(id);
  });

  document.querySelector("#instance-form")?.addEventListener("submit", async (event) => {
    event.preventDefault();
    const form = event.currentTarget as HTMLFormElement;
    const data = new FormData(form);
    const name = String(data.get("name") ?? "").trim();
    const minecraftVersion = String(data.get("minecraft_version") ?? "");
    const loader = String(data.get("loader") ?? "vanilla");
    const loaderVersion = String(data.get("loader_version") ?? "");
    const icon = String(data.get("icon") ?? "grass");
    const status = document.querySelector<HTMLElement>("#wizard-status");
    const submit = document.querySelector<HTMLButtonElement>("#create-instance-submit");

    if (!name || !minecraftVersion || (loader !== "vanilla" && !loaderVersion)) {
      if (status) status.textContent = "Complete the instance configuration.";
      return;
    }

    if (submit) {
      submit.disabled = true;
      submit.textContent = "Installing...";
    }
    if (status) status.textContent = "Downloading Minecraft files. This may take a while...";

    try {
      const instance = await invoke<Instance>("create_instance", {
        request: {
          name,
          minecraft_version: minecraftVersion,
          loader,
          loader_version: loaderVersion,
          icon,
        },
      });
      instances = [instance, ...instances];
      selectedInstanceId = instance.id;
      wizard?.close();
      navigateTo("play");
    } catch (error) {
      console.error("Unable to create Minecraft instance.", error);
      if (status) status.textContent = error instanceof Error ? error.message : String(error);
    } finally {
      if (submit) {
        submit.disabled = false;
        submit.textContent = "Create and install";
      }
    }
  });

  document.querySelector("#minecraft-version-select")?.addEventListener("change", () => {
    updateWizardSummary();
    void loadLoaderVersions();
  });
  document.querySelector("#loader-select")?.addEventListener("change", () => {
    void loadLoaderVersions();
  });
  document.querySelector("#loader-version-select")?.addEventListener("change", updateWizardSummary);
  document.querySelector<HTMLInputElement>('input[name="name"]')?.addEventListener("input", updateWizardSummary);

  document.querySelector("[data-open-instance]")?.addEventListener("click", async (event) => {
    const id = (event.currentTarget as HTMLElement).dataset.openInstance;
    if (!id) return;
    try {
      await invoke("open_instance_folder", { id });
      setPlayStatus("Instance folder opened.");
    } catch (error) {
      console.error("Unable to open instance folder.", error);
      setPlayStatus("Unable to open the instance folder.", true);
    }
  });

  document.querySelector("[data-launch-instance]")?.addEventListener("click", async (event) => {
    const id = (event.currentTarget as HTMLElement).dataset.launchInstance;
    if (!id) return;
    try {
      setPlayStatus("Starting Minecraft...");
      await invoke<number>("launch_instance", { id });
      setPlayStatus("Minecraft process started. Live output is available on the Logs page.");
    } catch (error) {
      console.error("Unable to launch Minecraft.", error);
      setPlayStatus(
        error instanceof Error ? error.message : String(error),
        true,
      );
    }
  });

  document.querySelector("[data-duplicate-instance]")?.addEventListener("click", async (event) => {
    const id = (event.currentTarget as HTMLElement).dataset.duplicateInstance;
    if (!id) return;
    try {
      const duplicate = await invoke<Instance>("duplicate_instance", { id });
      instances = [duplicate, ...instances];
      selectedInstanceId = duplicate.id;
      navigateTo("play");
    } catch (error) {
      console.error("Unable to duplicate instance.", error);
      setPlayStatus("Unable to duplicate the instance.", true);
    }
  });

  document.querySelector("[data-delete-instance]")?.addEventListener("click", async (event) => {
    const id = (event.currentTarget as HTMLElement).dataset.deleteInstance;
    if (!id || !window.confirm("Delete this Minecraft instance and its files?")) return;
    try {
      await invoke("delete_instance", { id });
      instances = instances.filter((instance) => instance.id !== id);
      selectedInstanceId = null;
      navigateTo("play");
    } catch (error) {
      console.error("Unable to delete instance.", error);
      setPlayStatus("Unable to delete the instance.", true);
    }
  });
};

const bindPageEvents = () => {
  document.querySelectorAll<HTMLElement>("[data-navigate]").forEach((element) => {
    element.addEventListener("click", () => {
      const target = element.dataset.navigate as Page;
      navigateTo(target);
    });
  });

  bindPlayEvents();
  bindLogsEvents();
  bindHomeEvents();
  bindStoreEvents();

  document.querySelectorAll<HTMLButtonElement>("[data-settings-category]").forEach((button) => {
    button.addEventListener("click", () => {
      settingsCategory = button.dataset.settingsCategory as SettingsCategory;
      document.querySelectorAll<HTMLButtonElement>("[data-settings-category]").forEach((item) => {
        item.classList.toggle("is-active", item === button);
      });
      const content = document.querySelector<HTMLElement>("#settings-content");
      const panel = document.querySelector<HTMLElement>("#settings-content-panel");
      if (content) content.innerHTML = renderSettingsCategory(settingsCategory);
      panel?.scrollTo({ top: 0, behavior: "smooth" });
      bindSettingsEvents();
    });
  });

  bindSettingsEvents();
  bindEnvironmentEvents();
};

const formatDuration = (seconds: number) => {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return hours ? `${hours}h ${minutes}m` : `${minutes}m`;
};

const renderMinecraftAnalytics = (analytics: MinecraftAnalytics) => {
  const container = document.querySelector<HTMLElement>(
    "[data-minecraft-analytics]",
  );
  if (!container) return;
  const maxWeekly = Math.max(...analytics.weekly_play_time.map(([, value]) => value), 1);
  const maxMonthly = Math.max(...analytics.monthly_play_time.map(([, value]) => value), 1);
  container.innerHTML = `
    <article class="analytics-card">
      <span class="card-label">Minecraft playtime</span>
      <h3>${formatDuration(analytics.total_play_time_seconds)}</h3>
      <small>From locally recorded sessions</small>
    </article>
    <article class="analytics-card">
      <span class="card-label">Most-played versions</span>
      ${
        analytics.most_played_versions.length
          ? `<ul>${analytics.most_played_versions.map(([version, seconds]) => `<li>${escapeHtml(version)} · ${formatDuration(seconds)}</li>`).join("")}</ul>`
          : `<small>No session data yet</small>`
      }
    </article>
    <article class="analytics-card analytics-wide">
      <span class="card-label">Monthly playtime</span>
      <div class="analytics-chart">
        ${analytics.monthly_play_time
          .map(
            ([month, seconds]) =>
              `<div class="analytics-bar-column"><span style="height:${Math.max(4, (seconds / maxMonthly) * 100)}%"></span><small>${escapeHtml(month)}</small></div>`,
          )
          .join("")}
      </div>
    </article>
    <article class="analytics-card analytics-wide">
      <span class="card-label">Weekly playtime</span>
      <div class="analytics-chart">
        ${analytics.weekly_play_time
          .map(
            ([day, seconds]) =>
              `<div class="analytics-bar-column"><span style="height:${Math.max(4, (seconds / maxWeekly) * 100)}%"></span><small>${escapeHtml(day)}</small></div>`,
          )
          .join("")}
      </div>
    </article>
    <article class="analytics-card">
      <span class="card-label">Most-used instances</span>
      ${
        analytics.most_used_instances.length
          ? `<ul>${analytics.most_used_instances.map(([name, seconds]) => `<li>${escapeHtml(name)} · ${formatDuration(seconds)}</li>`).join("")}</ul>`
          : `<span class="empty-inline">No instance data yet.</span>`
      }
    </article>
    <article class="analytics-card">
      <span class="card-label">Recently used instances</span>
      ${
        analytics.recent_instances.length
          ? `<ul>${analytics.recent_instances.map((name) => `<li>${escapeHtml(name)}</li>`).join("")}</ul>`
          : `<span class="empty-inline">No recently used instances.</span>`
      }
    </article>
    <article class="analytics-card">
      <span class="card-label">Most-played SMP servers</span>
      ${
        analytics.most_played_servers.length
          ? `<ul>${analytics.most_played_servers.map(([server, seconds]) => `<li>${escapeHtml(server)} · ${formatDuration(seconds)}</li>`).join("")}</ul>`
          : `<span class="empty-inline">No server activity recorded.</span>`
      }
    </article>
    <article class="analytics-card">
      <span class="card-label">Recently played servers</span>
      ${
        analytics.recent_servers.length
          ? `<ul>${analytics.recent_servers.map(([server, time]) => `<li>${escapeHtml(server)} · ${new Date(time * 1000).toLocaleDateString()}</li>`).join("")}</ul>`
          : `<span class="empty-inline">No recent server activity.</span>`
      }
    </article>
    <article class="analytics-card">
      <span class="card-label">Most-used mod loaders</span>
      ${
        analytics.most_used_loaders.length
          ? `<ul>${analytics.most_used_loaders.map(([loader, seconds]) => `<li>${escapeHtml(loader)} · ${formatDuration(seconds)}</li>`).join("")}</ul>`
          : `<span class="empty-inline">No loader data yet.</span>`
      }
    </article>
    <article class="analytics-card">
      <span class="card-label">Favorite SMP servers</span>
      <div class="favorite-server-editor">
        <input type="text" data-favorite-server placeholder="play.example.com" aria-label="Favorite SMP server" />
        <button type="button" class="path-control" data-add-favorite-server>Add</button>
      </div>
      <div data-favorite-server-list>${analytics.favorite_servers.length ? analytics.favorite_servers.map((server) => `<div class="favorite-server"><span>${escapeHtml(server)}</span><button type="button" data-remove-favorite-server="${escapeAttribute(server)}" aria-label="Remove ${escapeAttribute(server)}">×</button></div>`).join("") : '<span class="empty-inline">No favorite servers.</span>'}</div>
    </article>
    <article class="analytics-card analytics-wide">
      <span class="card-label">Gaming session history</span>
      ${
        analytics.sessions.length
          ? `<div class="session-history">${analytics.sessions.slice(-8).reverse().map((session) => `<div><strong>${escapeHtml(session.instance_name)}</strong><span>${escapeHtml(session.minecraft_version)} · ${formatDuration(session.duration_seconds)}</span><small>${new Date(session.start_time * 1000).toLocaleString()}</small></div>`).join("")}</div>`
          : `<span class="empty-inline">No recorded gaming sessions.</span>`
      }
    </article>
  `;
  bindFavoriteServerEvents();
};

const bindFavoriteServerEvents = () => {
  document.querySelector("[data-add-favorite-server]")?.addEventListener("click", async () => {
    const input = document.querySelector<HTMLInputElement>(
      "[data-favorite-server]",
    );
    const server = input?.value.trim() ?? "";
    if (!server) return;
    try {
      await invoke("save_favorite_minecraft_server", { server });
      await loadMinecraftAnalytics();
    } catch (error) {
      console.error("Unable to save favorite server.", error);
    }
  });
  document.querySelectorAll<HTMLButtonElement>(
    "[data-remove-favorite-server]",
  ).forEach((button) => {
    button.addEventListener("click", async () => {
      try {
        await invoke("remove_favorite_minecraft_server", {
          server: button.dataset.removeFavoriteServer,
        });
        await loadMinecraftAnalytics();
      } catch (error) {
        console.error("Unable to remove favorite server.", error);
      }
    });
  });
};

const loadMinecraftAnalytics = async () => {
  try {
    renderMinecraftAnalytics(
      await invoke<MinecraftAnalytics>("get_minecraft_analytics"),
    );
  } catch (error) {
    console.error("Unable to load Minecraft analytics.", error);
    const container = document.querySelector<HTMLElement>(
      "[data-minecraft-analytics]",
    );
    if (container) {
      container.innerHTML =
        '<article class="analytics-card analytics-wide"><span class="card-label">Minecraft analytics unavailable</span><p>Local analytics could not be read.</p></article>';
    }
  }
};

const bindHomeEvents = () => {
  if (!document.querySelector("[data-minecraft-analytics]")) return;
  document.querySelector("[data-refresh-dashboard]")?.addEventListener("click", () => {
    void loadMinecraftAnalytics();
  });
  void loadMinecraftAnalytics();
};

const setElyStoreStatus = (message: string, error = false) => {
  elyStoreStatus = message;
  const status = document.querySelector<HTMLElement>(
    "[data-ely-store-status]",
  );
  if (!status) return;
  status.textContent = message;
  status.classList.toggle("is-error", error);
};

const refreshStorePage = () => {
  if (!mainContent || activePage !== "store") return;
  mainContent.innerHTML = renderStore();
  bindStoreEvents(false);
};

const loadElyStore = async () => {
  try {
    const [oauth, state] = await Promise.all([
      invoke<ElyOAuthStatus>("get_ely_oauth_status"),
      invoke<ElyAccountState>("get_ely_account_state"),
    ]);
    elyOAuthStatus = oauth;
    elyAccount = state.account;
    elyStoreStatus = state.message;
    if (activePage !== "store") return;
    refreshStorePage();
  } catch (error) {
    console.error("Unable to load Ely.by account.", error);
    elyStoreStatus =
      error instanceof Error ? error.message : String(error);
    if (activePage !== "store") return;
    refreshStorePage();
  }
};

const bindStoreEvents = (load = true) => {
  if (!document.querySelector("[data-ely-store]")) return;
  document
    .querySelector("[data-ely-configure]")
    ?.addEventListener("click", async () => {
      const clientId = document.querySelector<HTMLInputElement>(
        "[data-ely-client-id]",
      )?.value;
      const clientSecret = document.querySelector<HTMLInputElement>(
        "[data-ely-client-secret]",
      )?.value;
      if (!clientId?.trim() || !clientSecret?.trim()) {
        setElyStoreStatus("Client ID and Client Secret are required.", true);
        return;
      }
      try {
        elyOAuthStatus = await invoke<ElyOAuthStatus>("configure_ely_oauth", {
          clientId,
          clientSecret,
        });
        setElyStoreStatus("OAuth configuration saved securely.");
        refreshStorePage();
      } catch (error) {
        console.error("Unable to configure Ely.by OAuth.", error);
        setElyStoreStatus(
          error instanceof Error ? error.message : String(error),
          true,
        );
      }
    });

  document
    .querySelector("[data-ely-connect]")
    ?.addEventListener("click", async () => {
      setElyStoreStatus("Opening Ely.by authorization...");
      try {
        elyAccount = await invoke<ElyAccountRecord>("start_ely_auth");
        elyStoreStatus = "Ely.by account connected.";
        refreshStorePage();
      } catch (error) {
        console.error("Ely.by authentication failed.", error);
        setElyStoreStatus(
          error instanceof Error ? error.message : String(error),
          true,
        );
      }
    });

  document
    .querySelector("[data-ely-disconnect]")
    ?.addEventListener("click", async () => {
      if (!window.confirm("Disconnect your Ely.by account?")) return;
      try {
        const state = await invoke<ElyAccountState>("disconnect_ely_account");
        elyAccount = state.account;
        elyStoreStatus = state.message;
        refreshStorePage();
      } catch (error) {
        console.error("Unable to disconnect Ely.by account.", error);
        setElyStoreStatus(
          error instanceof Error ? error.message : String(error),
          true,
        );
      }
    });

  if (load) void loadElyStore();
};

const navigateTo = (page: Page) => {
  if (!mainContent) return;

  if (activePage === "logs" && page !== "logs") {
    clearConsoleSession();
  }

  const pages = {
    home: renderHome,
    play: renderPlay,
    store: renderStore,
    logs: renderLogs,
    settings: renderSettings,
  };
  mainContent.innerHTML = pages[page]();
  mainContent.classList.toggle("settings-open", page === "settings");
  mainContent.scrollTo({ top: 0, behavior: "smooth" });

  navButtons.forEach((button) => {
    const active = button.dataset.page === page;
    button.classList.toggle("is-active", active);
    button.setAttribute("aria-current", active ? "page" : "false");
  });

  history.replaceState(null, "", `#${page}`);
  activePage = page;
  bindPageEvents();
};

const initialPage = location.hash.slice(1);
const normalizedInitialPage = initialPage === "instances" ? "play" : initialPage;
void loadInstances().then(() =>
  navigateTo(
    ["home", "play", "store", "logs", "settings"].includes(normalizedInitialPage)
      ? (normalizedInitialPage as Page)
      : "home",
  ),
);

navButtons.forEach((button) => {
  button.addEventListener("click", () => navigateTo(button.dataset.page as Page));
});
