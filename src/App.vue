<script setup>
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";

const workspace = ref(null);
const workflow = ref(null);
const error = ref("");
const customPath = ref("");
const busy = ref(false);
const initialized = ref(false);
const lastBaseDir = ref(null);
const rawEntries = ref([]);
const summaries = ref([]);
const graphDeltas = ref([]);
const deliverables = ref([]);
const searchQuery = ref("");
const settingsState = ref({ last_workspace_root: null });
const orchestratorMessage = ref("");
const orchestratorError = ref("");
const showSettings = ref(false);
const showIngestPreview = ref(true);
const ingestPreviewHtml = ref("");
let previewTimeout = null;
const viewer = reactive({
  visible: false,
  path: "",
  content: "",
  error: "",
});
const entryState = reactive({});
const ingestForm = reactive({
  title: "",
  content: "",
});
const ingestBusy = ref(false);
const ingestMessage = ref("");
const ingestError = ref("");

const stageOrder = ["Ingestion", "ParallelEnrichment", "Generation"];
const stageLabels = {
  Ingestion: "Ingestion Stage",
  ParallelEnrichment: "Parallel Enrichment Stage",
  Generation: "Generation Stage",
};

const summaryIndex = computed(() => {
  const map = new Map();
  summaries.value.forEach((artifact) => {
    map.set(artifact.source_folder, artifact);
  });
  return map;
});

const conceptIndex = computed(() => {
  const map = new Map();
  graphDeltas.value.forEach((artifact) => {
    map.set(artifact.source_folder, artifact);
  });
  return map;
});

const deliverableIndex = computed(() => {
  const map = new Map();
  deliverables.value.forEach((artifact) => {
    map.set(artifact.source_folder, artifact);
  });
  return map;
});

const STORAGE_CAPACITY = 1024 * 1024 * 1024 * 1024; // 1 TB default envelope

const normalizedSearch = computed(() => searchQuery.value.trim().toLowerCase());

const filteredRawEntries = computed(() => {
  const needle = normalizedSearch.value;
  if (!needle) {
    return rawEntries.value;
  }

  return rawEntries.value.filter((entry) =>
    [entry.folder, entry.notes_path]
      .filter(Boolean)
      .some((value) => value.toLowerCase().includes(needle))
  );
});

const filteredSummaries = computed(() => {
  const needle = normalizedSearch.value;
  if (!needle) {
    return summaries.value;
  }

  return summaries.value.filter((artifact) =>
    [artifact.source_folder, artifact.summary?.executive]
      .filter(Boolean)
      .some((value) => value.toLowerCase().includes(needle))
  );
});

const filteredDeliverables = computed(() => {
  const needle = normalizedSearch.value;
  if (!needle) {
    return deliverables.value;
  }

  return deliverables.value.filter((artifact) =>
    [artifact.title, artifact.source_folder, artifact.markdown]
      .filter(Boolean)
      .some((value) => value.toLowerCase().includes(needle))
  );
});

const storageMetrics = computed(() => buildStorageMetrics());

const recentArtifacts = computed(() => {
  const items = [];

  rawEntries.value.forEach((entry) => {
    items.push({
      id: `raw-${entry.folder}`,
      type: "Raw",
      name: entry.folder,
      path: entry.notes_path,
      timestamp: coerceTimestamp(entry.modified_at || entry.created_at),
      summary: entry.modified_at_human || entry.created_at_human || "Captured note",
    });
  });

  summaries.value.forEach((artifact) => {
    items.push({
      id: `summary-${artifact.source_folder}`,
      type: "Summary",
      name: artifact.source_folder,
      path: artifact.path,
      timestamp: coerceTimestamp(artifact.generated_at),
      summary: artifact.summary?.executive || "Generated summary",
      adk: artifact.adk_used,
    });
  });

  deliverables.value.forEach((artifact) => {
    items.push({
      id: `deliverable-${artifact.source_folder}`,
      type: "Deliverable",
      name: artifact.title || artifact.source_folder,
      path: artifact.path,
      timestamp: coerceTimestamp(artifact.generated_at),
      summary:
        artifact.generated_at_human ||
        artifact.generated_at ||
        "Synthesized deliverable",
      adk: artifact.adk_used,
    });
  });

  return items
    .filter((item) => item.path)
    .sort((a, b) => b.timestamp - a.timestamp);
});

function buildStorageMetrics() {
  const rawBytes = rawEntries.value.reduce(
    (sum, entry) => sum + (entry.size ?? 0),
    0
  );

  const summaryBytes = summaries.value.reduce(
    (sum, artifact) => sum + estimateTextBytes(artifact.summary),
    0
  );

  const conceptBytes = graphDeltas.value.reduce(
    (sum, artifact) => sum + estimateObjectBytes(artifact),
    0
  );

  const deliverableBytes = deliverables.value.reduce((sum, artifact) => {
    const markdownBytes = estimateTextBytes(artifact.markdown);
    const htmlBytes = estimateTextBytes(artifact.html);
    return sum + markdownBytes + htmlBytes;
  }, 0);

  const used = rawBytes + summaryBytes + conceptBytes + deliverableBytes;
  const capacity = STORAGE_CAPACITY;
  const free = Math.max(capacity - used, 0);

  const categories = [
    {
      key: "raw",
      label: "Raw Notes",
      value: rawBytes,
      color: "#2563eb",
    },
    {
      key: "summaries",
      label: "Summaries",
      value: summaryBytes,
      color: "#8b5cf6",
    },
    {
      key: "concepts",
      label: "Concept Graph",
      value: conceptBytes,
      color: "#14b8a6",
    },
    {
      key: "deliverables",
      label: "Deliverables",
      value: deliverableBytes,
      color: "#f97316",
    },
  ];

  return {
    capacity,
    used,
    free,
    capacityDisplay: formatBytes(capacity),
    usedDisplay: formatBytes(used),
    freeDisplay: formatBytes(free),
    categories: categories.map((item) => ({
      ...item,
      display: formatBytes(item.value),
      percentage: calculatePercentage(item.value, capacity),
    })),
  };
}

function coerceTimestamp(raw) {
  const parsed = Date.parse(raw ?? "");
  return Number.isNaN(parsed) ? 0 : parsed;
}

function estimateTextBytes(value) {
  if (!value) {
    return 0;
  }
  if (typeof value === "string") {
    return value.length * 2;
  }
  if (Array.isArray(value)) {
    return value.reduce((sum, part) => sum + estimateTextBytes(part), 0);
  }
  if (typeof value === "object") {
    return estimateTextBytes(JSON.stringify(value));
  }
  return String(value).length * 2;
}

function estimateObjectBytes(value) {
  if (!value) {
    return 0;
  }
  try {
    return JSON.stringify(value).length * 2;
  } catch (err) {
    console.warn("Failed to measure object size", err);
    return 0;
  }
}

function formatBytes(bytes) {
  if (!bytes) {
    return "0 B";
  }

  const units = ["B", "KB", "MB", "GB", "TB"];
  let size = bytes;
  let index = 0;

  while (size >= 1024 && index < units.length - 1) {
    size /= 1024;
    index += 1;
  }

  const value = size >= 10 || index === 0 ? size.toFixed(0) : size.toFixed(1);
  return `${value} ${units[index]}`;
}

function calculatePercentage(value, total) {
  if (!total) {
    return 0;
  }
  return Math.round((value / total) * 100);
}

function formatEntryDate(entry) {
  return (
    entry.modified_at_human ||
    entry.modified_at ||
    entry.created_at_human ||
    entry.created_at ||
    "—"
  );
}

function formatSize(bytes) {
  return formatBytes(bytes ?? 0);
}

async function loadSettings() {
  try {
    const settings = await invoke("load_settings");
    settingsState.value = settings ?? { last_workspace_root: null };
    const savedRoot = settings?.last_workspace_root ?? "";
    customPath.value = savedRoot;
    lastBaseDir.value = savedRoot.length > 0 ? savedRoot : null;
  } catch (err) {
    error.value = err?.message ?? String(err);
  }
}

async function openPath(targetPath) {
  if (!targetPath) {
    return;
  }
  try {
    viewer.visible = true;
    viewer.path = targetPath;
    viewer.error = "";
    viewer.content = await invoke("read_file_contents", { path: targetPath });
  } catch (err) {
    viewer.error = err?.message ?? String(err);
    viewer.content = "";
    viewer.visible = true;
  }
}

async function clearSavedRoot() {
  try {
    const updated = await invoke("save_settings", {
      settings: { last_workspace_root: null },
    });
    settingsState.value = updated ?? { last_workspace_root: null };
    customPath.value = "";
    lastBaseDir.value = null;
  } catch (err) {
    orchestratorError.value = err?.message ?? String(err);
  }
}

function toggleSettings() {
  showSettings.value = !showSettings.value;
}

function schedulePreview(markdown) {
  if (!showIngestPreview.value) {
    ingestPreviewHtml.value = "";
    return;
  }

  if (!markdown || markdown.trim().length === 0) {
    ingestPreviewHtml.value = "";
    if (previewTimeout) {
      clearTimeout(previewTimeout);
      previewTimeout = null;
    }
    return;
  }

  if (previewTimeout) {
    clearTimeout(previewTimeout);
  }

  previewTimeout = setTimeout(async () => {
    try {
      ingestPreviewHtml.value = await invoke("render_markdown_preview", {
        markdown,
      });
    } catch (err) {
      ingestPreviewHtml.value = "";
      orchestratorError.value = err?.message ?? String(err);
    }
  }, 200);
}

watch(
  () => ingestForm.content,
  (value) => {
    schedulePreview(value ?? "");
  },
  { immediate: true }
);

watch(
  () => showIngestPreview.value,
  (enabled) => {
    if (enabled) {
      schedulePreview(ingestForm.content ?? "");
    } else if (previewTimeout) {
      clearTimeout(previewTimeout);
      ingestPreviewHtml.value = "";
    }
  }
);

onBeforeUnmount(() => {
  if (previewTimeout) {
    clearTimeout(previewTimeout);
  }
});

function closeViewer() {
  viewer.visible = false;
  viewer.path = "";
  viewer.content = "";
  viewer.error = "";
}

function formatGeneratorMessage(artifact) {
  const readable = humanizeIsoSlug(
    artifact.source_folder,
    artifact.generated_at_human
  );
  return readable
    ? `Deliverable generated for ${readable}`
    : `Deliverable generated for ${artifact.source_folder}`;
}

function formatIngestMessage(result) {
  const readable = humanizeIsoSlug(result.folder, result.created_at_human);
  return readable ? `Saved ${readable}` : `Saved ${result.folder}`;
}

function humanizeIsoSlug(slug, dateHint) {
  if (!slug) {
    return null;
  }

  const parts = slug.split("-");
  if (parts.length < 2) {
    return null;
  }

  const [timestamp, ...rest] = parts;
  const date = dateHint || parseIsoTimestamp(timestamp);
  const label = rest.join(" ");

  if (!date) {
    return null;
  }

  return `${date} — ${label}`.trim();
}

function parseIsoTimestamp(raw) {
  if (!raw || raw.length < 8) {
    return null;
  }

  const year = raw.slice(0, 4);
  const month = raw.slice(4, 6);
  const day = raw.slice(6, 8);
  const hasTime = raw.length >= 15;

  const monthNames = [
    "Jan",
    "Feb",
    "Mar",
    "Apr",
    "May",
    "Jun",
    "Jul",
    "Aug",
    "Sep",
    "Oct",
    "Nov",
    "Dec",
  ];

  const monthIndex = Number(month) - 1;
  if (monthIndex < 0 || monthIndex >= monthNames.length) {
    return null;
  }

  let timeSuffix = "";
  if (hasTime) {
    const hours = raw.slice(9, 11);
    const minutes = raw.slice(11, 13);
    timeSuffix = ` ${hours}:${minutes}`;
  }

  return `${monthNames[monthIndex]} ${day}, ${year}${timeSuffix}`;
}

async function bootstrapWorkspace() {
  if (busy.value) {
    return;
  }

  error.value = "";
  busy.value = true;

  try {
    const currentPath = customPath.value ?? "";
    const trimmed = currentPath.trim();
    const baseDir = trimmed.length > 0 ? trimmed : null;
    lastBaseDir.value = baseDir;

    workspace.value = await invoke("ensure_workspace", {
      baseDir,
    });
    workflow.value = await invoke("get_default_workflow");
    await loadRawEntries();
    await Promise.all([loadSummaries(), loadGraphDeltas(), loadDeliverables()]);
    const refreshedSettings = await invoke("load_settings");
    settingsState.value = refreshedSettings ?? { last_workspace_root: baseDir };
    orchestratorError.value = "";
    orchestratorMessage.value = "";
  } catch (err) {
    error.value = err?.message ?? String(err);
  } finally {
    busy.value = false;
    initialized.value = true;
  }
}

async function loadRawEntries() {
  try {
    rawEntries.value = await invoke("list_raw_entries", {
      baseDir: lastBaseDir.value,
    });
    ingestError.value = "";
    rawEntries.value.forEach((entry) => ensureEntryState(entry.folder));
  } catch (err) {
    ingestError.value = err?.message ?? String(err);
  }
}

function ensureEntryState(folder) {
  if (!entryState[folder]) {
    entryState[folder] = {
      summarizing: false,
      extracting: false,
      generating: false,
    };
  }
}

async function loadSummaries() {
  try {
    summaries.value = await invoke("list_summaries", {
      baseDir: lastBaseDir.value,
    });
  } catch (err) {
    orchestratorError.value = err?.message ?? String(err);
  }
}

async function loadGraphDeltas() {
  try {
    graphDeltas.value = await invoke("list_graph_deltas", {
      baseDir: lastBaseDir.value,
    });
  } catch (err) {
    orchestratorError.value = err?.message ?? String(err);
  }
}

async function loadDeliverables() {
  try {
    deliverables.value = await invoke("list_deliverables", {
      baseDir: lastBaseDir.value,
    });
  } catch (err) {
    orchestratorError.value = err?.message ?? String(err);
  }
}

async function ingestRaw() {
  if (ingestBusy.value) {
    return;
  }

  ingestError.value = "";
  ingestMessage.value = "";

  const content = ingestForm.content;
  if (!content.trim()) {
    ingestError.value = "Please provide content to ingest.";
    return;
  }

  ingestBusy.value = true;

  try {
    const result = await invoke("ingest_raw_notes", {
      baseDir: lastBaseDir.value,
      title: ingestForm.title?.trim() || null,
      content,
    });

    ingestMessage.value = formatIngestMessage(result);
    ingestForm.title = "";
    ingestForm.content = "";

    await loadRawEntries();
    await Promise.all([loadSummaries(), loadGraphDeltas(), loadDeliverables()]);
  } catch (err) {
    ingestError.value = err?.message ?? String(err);
  } finally {
    ingestBusy.value = false;
  }
}

async function runSummarizer(folder) {
  ensureEntryState(folder);
  if (entryState[folder].summarizing) {
    return;
  }

  entryState[folder].summarizing = true;
  orchestratorError.value = "";

  try {
    const artifact = await invoke("summarize_entry", {
      baseDir: lastBaseDir.value,
      folder,
    });
    orchestratorMessage.value = `Summary updated for ${artifact.source_folder}`;
    await loadSummaries();
  } catch (err) {
    orchestratorError.value = err?.message ?? String(err);
  } finally {
    entryState[folder].summarizing = false;
  }
}

async function runKeyConceptExtraction(folder) {
  ensureEntryState(folder);
  if (entryState[folder].extracting) {
    return;
  }

  entryState[folder].extracting = true;
  orchestratorError.value = "";

  try {
    const artifact = await invoke("extract_key_concepts", {
      baseDir: lastBaseDir.value,
      folder,
    });
    orchestratorMessage.value = `Concept graph updated for ${artifact.source_folder}`;
    await loadGraphDeltas();
  } catch (err) {
    orchestratorError.value = err?.message ?? String(err);
  } finally {
    entryState[folder].extracting = false;
  }
}

async function runGenerator(folder) {
  ensureEntryState(folder);
  if (entryState[folder].generating) {
    return;
  }

  entryState[folder].generating = true;
  orchestratorError.value = "";

  try {
    const artifact = await invoke("generate_deliverable", {
      baseDir: lastBaseDir.value,
      folder,
    });
    orchestratorMessage.value = formatGeneratorMessage(artifact);
    await loadDeliverables();
  } catch (err) {
    orchestratorError.value = err?.message ?? String(err);
  } finally {
    entryState[folder].generating = false;
  }
}

const stageGroups = computed(() => {
  if (!workflow.value?.agents) {
    return [];
  }

  return stageOrder
    .map((stage) => ({
      stage,
      label: stageLabels[stage] ?? stage,
      agents: workflow.value.agents.filter((agent) => agent.stage === stage),
    }))
    .filter((group) => group.agents.length > 0);
});

onMounted(async () => {
  await loadSettings();
  await bootstrapWorkspace();
});
</script>

<template>
  <div class="app-frame">
    <aside class="nav-rail">
      <button class="nav-logo" aria-label="Universal AI Workspace" @click="bootstrapWorkspace" :disabled="busy">
        <span>UA</span>
      </button>
      <div class="nav-group">
        <button class="nav-item active" type="button" aria-label="Dashboard">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
            <path d="M3.75 9.75L12 3l8.25 6.75V20a.75.75 0 01-.75.75H14.5a.75.75 0 01-.75-.75v-4.5h-3.5V20a.75.75 0 01-.75.75H4.5a.75.75 0 01-.75-.75V9.75z" />
          </svg>
        </button>
        <button class="nav-item" type="button" aria-label="Timeline">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
            <path d="M3.75 6.75h16.5M3.75 12h10.5M3.75 17.25h7.5" stroke-linecap="round" />
          </svg>
        </button>
        <button class="nav-item" type="button" aria-label="Bookmarks">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
            <path d="M6.75 4.5A2.25 2.25 0 019 2.25h6a2.25 2.25 0 012.25 2.25v16.5L12 17.25 6.75 21V4.5z" stroke-linejoin="round" />
          </svg>
        </button>
        <button class="nav-item" type="button" aria-label="Clock">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
            <path d="M12 3.75a8.25 8.25 0 110 16.5 8.25 8.25 0 010-16.5z" />
            <path d="M12 7.5v4.5l2.25 2.25" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
        <button class="nav-item" type="button" aria-label="Agents">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
            <path d="M12 3.75a3.75 3.75 0 110 7.5 3.75 3.75 0 010-7.5zM5.25 18.75a6.75 6.75 0 0113.5 0v.75H5.25v-.75z" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
      </div>
      <div class="nav-group nav-bottom">
        <button class="nav-item" type="button" aria-label="Recycle bin">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
            <path d="M6.75 7.5h10.5M9 7.5V5.25A1.5 1.5 0 0110.5 3.75h3a1.5 1.5 0 011.5 1.5V7.5m2.25 0V19.5a1.5 1.5 0 01-1.5 1.5h-9a1.5 1.5 0 01-1.5-1.5V7.5h12z" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
      </div>
    </aside>

    <aside class="workspace-sidebar">
      <div class="sidebar-header">
        <h2>Workspace</h2>
        <p v-if="workspace">{{ workspace.root }}</p>
        <p v-else>Initialize a workspace to get started.</p>
      </div>

      <form class="workspace-form" @submit.prevent="bootstrapWorkspace">
        <label for="workspace-path">Workspace location</label>
        <div class="form-row">
          <input
            id="workspace-path"
            v-model="customPath"
            type="text"
            placeholder="~/Documents/universal-ai"
            :disabled="busy"
          />
          <button type="submit" :disabled="busy">
            {{ busy ? (initialized ? "Refreshing…" : "Ensuring…") : "Ensure" }}
          </button>
        </div>
        <p v-if="error" class="sidebar-error">{{ error }}</p>
        <div v-if="settingsState.last_workspace_root" class="last-workspace">
          <span>Last saved root</span>
          <code>{{ settingsState.last_workspace_root }}</code>
          <div class="last-actions">
            <button type="button" class="link" @click="openPath(settingsState.last_workspace_root)">Open</button>
            <button type="button" class="link" @click="clearSavedRoot">Clear</button>
          </div>
        </div>
      </form>

      <div class="sidebar-tabs">
        <button class="tab active" type="button">Folders</button>
        <button class="tab" type="button" disabled>Tags</button>
      </div>

      <div class="tree-section">
        <div class="tree-heading">
          <h3>Active entries</h3>
          <button type="button" class="ghost" @click="loadRawEntries" :disabled="ingestBusy">Reload</button>
        </div>
        <p v-if="filteredRawEntries.length === 0" class="empty-state">
          No raw entries captured yet. Ingest content to seed the workspace.
        </p>
        <ul v-else class="tree-list">
          <li v-for="entry in filteredRawEntries" :key="entry.folder">
            <div class="tree-item">
              <div>
                <strong>{{ entry.folder }}</strong>
                <p>{{ formatEntryDate(entry) }}</p>
              </div>
              <div class="tree-actions">
                <button type="button" class="link" @click="openPath(entry.notes_path)">Open</button>
              </div>
            </div>
            <div class="tree-meta">
              <span>{{ formatSize(entry.size) }}</span>
              <div class="tree-badges">
                <span v-if="summaryIndex.get(entry.folder)" class="badge">Summary</span>
                <span v-if="conceptIndex.get(entry.folder)" class="badge badge-alt">Concepts</span>
                <span v-if="deliverableIndex.get(entry.folder)" class="badge badge-tertiary">Deliverable</span>
                <span
                  v-if="
                    summaryIndex.get(entry.folder)?.adk_used ||
                    conceptIndex.get(entry.folder)?.adk_used ||
                    deliverableIndex.get(entry.folder)?.adk_used
                  "
                  class="badge badge-adk"
                >ADK</span>
              </div>
            </div>
          </li>
        </ul>
      </div>

      <div class="sidebar-footer">
        <button type="button" class="ghost wide" @click="toggleSettings">
          {{ showSettings ? "Hide" : "Show" }} workflow
        </button>
        <div class="sidebar-status">
          <span v-if="orchestratorMessage">{{ orchestratorMessage }}</span>
          <span v-if="orchestratorError" class="error-text">{{ orchestratorError }}</span>
        </div>
      </div>
    </aside>

    <main class="dashboard">
      <header class="dashboard-top">
        <div class="hero-copy">
          <h1>Universal AI Workspace</h1>
          <p>Monitor your knowledge base, orchestrate agents, and review deliverables from a single glass pane.</p>
        </div>
        <div class="dashboard-actions">
          <div class="search-field">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M11 4a7 7 0 015.657 11.285l4.179 4.178-1.414 1.415-4.178-4.18A7 7 0 1111 4zm0 2a5 5 0 100 10 5 5 0 000-10z" fill="currentColor" />
            </svg>
            <input
              v-model="searchQuery"
              type="search"
              placeholder="Search entries, artifacts, and deliverables…"
            />
          </div>
          <button type="button" class="primary" @click="bootstrapWorkspace" :disabled="busy">
            {{ busy ? (initialized ? "Refreshing…" : "Preparing…") : "Sync workspace" }}
          </button>
        </div>
      </header>

      <section class="storage-card card">
        <header>
          <div>
            <h2>Storage overview</h2>
            <p>Track the footprint of raw notes, summaries, and generated assets.</p>
          </div>
          <span class="storage-total">
            You’ve used {{ storageMetrics.usedDisplay }} of {{ storageMetrics.capacityDisplay }}
          </span>
        </header>
        <div class="storage-progress">
          <div
            v-for="category in storageMetrics.categories"
            :key="category.key"
            class="storage-segment"
            :style="{ '--segment-color': category.color, '--segment-flex': Math.max(category.value, 1) }"
          ></div>
        </div>
        <div class="storage-meta">
          <span class="free-space">Free space {{ storageMetrics.freeDisplay }}</span>
        </div>
        <ul class="storage-legend">
          <li v-for="category in storageMetrics.categories" :key="category.key">
            <span class="dot" :style="{ backgroundColor: category.color }"></span>
            <span>{{ category.label }}</span>
            <strong>{{ category.display }}</strong>
            <small>{{ category.percentage }}%</small>
          </li>
        </ul>
      </section>

      <div class="dashboard-grid">
        <div class="primary-column">
          <section class="card section-card">
            <header class="section-header">
              <div>
                <h2>Folders</h2>
                <p>Quick access to your most recent ingested notes.</p>
              </div>
            </header>
            <div class="folder-grid">
              <article v-for="entry in filteredRawEntries.slice(0, 4)" :key="entry.folder" class="folder-card">
                <header>
                  <h3>{{ entry.folder }}</h3>
                  <small>{{ formatEntryDate(entry) }}</small>
                </header>
                <div class="folder-body">
                  <span class="folder-size">{{ formatSize(entry.size) }}</span>
                  <div class="folder-tags">
                    <span v-if="summaryIndex.get(entry.folder)" class="badge">Summary</span>
                    <span v-if="conceptIndex.get(entry.folder)" class="badge badge-alt">Concepts</span>
                    <span v-if="deliverableIndex.get(entry.folder)" class="badge badge-tertiary">Deliverable</span>
                  </div>
                </div>
                <footer>
                  <button type="button" class="ghost" @click="openPath(entry.notes_path)">Open</button>
                  <button
                    type="button"
                    class="ghost"
                    :disabled="entryState[entry.folder]?.summarizing"
                    @click="runSummarizer(entry.folder)"
                  >
                    {{ entryState[entry.folder]?.summarizing ? "Summarizing…" : "Run summary" }}
                  </button>
                  <button
                    type="button"
                    class="ghost"
                    :disabled="entryState[entry.folder]?.generating"
                    @click="runGenerator(entry.folder)"
                  >
                    {{ entryState[entry.folder]?.generating ? "Generating…" : "Synthesize" }}
                  </button>
                </footer>
              </article>
              <p v-if="filteredRawEntries.length === 0" class="empty-state">
                No entries match your search. Capture new notes to populate this area.
              </p>
            </div>
          </section>

          <section class="card section-card">
            <header class="section-header">
              <div>
                <h2>Recent artifacts</h2>
                <p>Review the latest outputs across agents.</p>
              </div>
            </header>
            <div class="artifact-list">
              <article v-for="artifact in recentArtifacts.slice(0, 6)" :key="artifact.id" class="artifact-row">
                <div class="artifact-icon" :class="artifact.type.toLowerCase()">
                  <span>{{ artifact.type[0] }}</span>
                </div>
                <div class="artifact-meta">
                  <strong>{{ artifact.name }}</strong>
                  <span>{{ artifact.summary }}</span>
                </div>
                <div class="artifact-actions">
                  <span v-if="artifact.adk" class="badge badge-adk">ADK</span>
                  <button type="button" class="ghost" @click="openPath(artifact.path)">Open</button>
                </div>
              </article>
              <p v-if="recentArtifacts.length === 0" class="empty-state">
                No artifacts yet. Run the agents to generate outputs.
              </p>
            </div>
          </section>

          <section v-if="filteredSummaries.length" class="card section-card summaries-card">
            <header class="section-header">
              <div>
                <h2>Summaries</h2>
                <p>Executive synopses generated by the summarizer agent.</p>
              </div>
            </header>
            <div class="summary-list">
              <article v-for="artifact in filteredSummaries" :key="artifact.path" class="summary-item">
                <header>
                  <h3>{{ artifact.source_folder }}</h3>
                  <div class="summary-meta">
                    <span>{{ artifact.generated_at_human || artifact.generated_at }}</span>
                    <span v-if="artifact.adk_used" class="badge badge-adk">ADK</span>
                  </div>
                </header>
                <p class="summary-body">{{ artifact.summary?.executive }}</p>
                <footer>
                  <button type="button" class="ghost" @click="openPath(artifact.path)">Open summary</button>
                </footer>
              </article>
            </div>
          </section>

          <section v-if="filteredDeliverables.length" class="card section-card deliverables-card">
            <header class="section-header">
              <div>
                <h2>Deliverables</h2>
                <p>Polished outputs ready for stakeholders.</p>
              </div>
            </header>
            <div class="deliverable-list">
              <article v-for="artifact in filteredDeliverables" :key="artifact.path" class="deliverable-item">
                <header>
                  <div>
                    <h3>{{ artifact.title || artifact.source_folder }}</h3>
                    <small>{{ artifact.source_folder }}</small>
                  </div>
                  <div class="summary-meta">
                    <span>{{ artifact.generated_at_human || artifact.generated_at }}</span>
                    <span v-if="artifact.adk_used" class="badge badge-adk">ADK</span>
                  </div>
                </header>
                <p class="deliverable-preview">{{ artifact.markdown }}</p>
                <footer>
                  <button type="button" class="ghost" @click="openPath(artifact.path)">Open deliverable</button>
                  <button
                    v-if="artifact.adk_log_path"
                    type="button"
                    class="ghost"
                    @click="openPath(artifact.adk_log_path)"
                  >
                    View ADK JSON
                  </button>
                </footer>
              </article>
            </div>
          </section>

          <section v-if="workflow && showSettings" class="card workflow-panel">
            <header class="section-header">
              <div>
                <h2>Agent workflow</h2>
                <p>{{ workflow.description }}</p>
              </div>
              <span class="workflow-label">{{ workflow.label }}</span>
            </header>
            <div class="workflow-grid">
              <article v-for="group in stageGroups" :key="group.stage" class="workflow-stage">
                <h3>{{ group.label }}</h3>
                <ul>
                  <li v-for="agent in group.agents" :key="agent.id">
                    <div class="agent-header">
                      <strong>{{ agent.name }}</strong>
                      <code>{{ agent.id }}</code>
                    </div>
                    <p>{{ agent.summary }}</p>
                    <div v-if="agent.inputs?.length" class="io-block">
                      <span>Reads</span>
                      <ul>
                        <li v-for="spec in agent.inputs" :key="spec.label">
                          <strong>{{ spec.label }}</strong>
                          <code>{{ spec.location }}</code>
                        </li>
                      </ul>
                    </div>
                    <div v-if="agent.outputs?.length" class="io-block">
                      <span>Writes</span>
                      <ul>
                        <li v-for="spec in agent.outputs" :key="spec.label">
                          <strong>{{ spec.label }}</strong>
                          <code>{{ spec.location }}</code>
                        </li>
                      </ul>
                    </div>
                  </li>
                </ul>
              </article>
            </div>
          </section>
        </div>

        <div class="secondary-column">
          <section class="card ingest-card">
            <header class="section-header">
              <div>
                <h2>Ingest notes</h2>
                <p>Drop transcripts or research to kick off enrichment.</p>
              </div>
            </header>
            <form class="ingest-form" @submit.prevent="ingestRaw">
              <label class="form-label" for="ingest-title">Title</label>
              <input
                id="ingest-title"
                v-model="ingestForm.title"
                type="text"
                placeholder="Daily standup sync"
                :disabled="ingestBusy"
              />

              <label class="form-label" for="ingest-content">Content</label>
              <textarea
                id="ingest-content"
                v-model="ingestForm.content"
                rows="6"
                placeholder="Paste transcript, notes, or chat logs here..."
                :disabled="ingestBusy"
              ></textarea>

              <div class="preview-toggle">
                <label>
                  <input type="checkbox" v-model="showIngestPreview" /> Live Markdown preview
                </label>
              </div>

              <div v-if="showIngestPreview" class="ingest-preview">
                <h4>Preview</h4>
                <div
                  class="preview-surface"
                  v-html="ingestPreviewHtml || '<p class=\'placeholder\'>Nothing to preview yet.</p>'"
                ></div>
              </div>

              <div class="ingest-actions">
                <button type="submit" :disabled="ingestBusy">
                  {{ ingestBusy ? "Saving…" : "Ingest notes" }}
                </button>
                <span v-if="ingestMessage" class="success">{{ ingestMessage }}</span>
                <span v-if="ingestError" class="error">{{ ingestError }}</span>
              </div>
            </form>
          </section>

          <section class="card insights-card">
            <header class="section-header">
              <div>
                <h2>Workspace insights</h2>
                <p>Operational signals for your current run.</p>
              </div>
            </header>
            <ul class="insights-list">
              <li>
                <span class="label">Workflow</span>
                <span class="value">{{ workflow?.label || 'Default pipeline' }}</span>
              </li>
              <li>
                <span class="label">Entries</span>
                <span class="value">{{ rawEntries.length }}</span>
              </li>
              <li>
                <span class="label">Summaries</span>
                <span class="value">{{ summaries.length }}</span>
              </li>
              <li>
                <span class="label">Deliverables</span>
                <span class="value">{{ deliverables.length }}</span>
              </li>
            </ul>
            <div v-if="orchestratorMessage" class="info-banner">
              {{ orchestratorMessage }}
            </div>
            <div v-if="orchestratorError" class="error-banner">
              {{ orchestratorError }}
            </div>
          </section>
        </div>
      </div>

      <div v-if="viewer.visible" class="viewer-overlay" @click.self="closeViewer">
        <div class="viewer-modal">
          <header class="viewer-header">
            <div class="viewer-meta">
              <h3>Preview</h3>
              <code>{{ viewer.path }}</code>
            </div>
            <button class="ghost" @click="closeViewer">Close</button>
          </header>
          <div v-if="viewer.error" class="viewer-error">{{ viewer.error }}</div>
          <pre v-else class="viewer-content">{{ viewer.content }}</pre>
        </div>
      </div>
    </main>
  </div>
</template>


<style>
:root {
  font-family: 'Inter', system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
  font-size: 16px;
  line-height: 1.5;
  font-weight: 400;
  color: #0f172a;
  background-color: #f4f6fb;
  text-rendering: optimizeLegibility;
  -webkit-font-smoothing: antialiased;
}

body {
  margin: 0;
  background: #f4f6fb;
}

button,
input,
textarea {
  font: inherit;
  color: inherit;
}

button {
  border: none;
  cursor: pointer;
  background: none;
}

button:disabled {
  cursor: not-allowed;
  opacity: 0.6;
}

input,
textarea {
  border: 1px solid #d8dee9;
  border-radius: 12px;
  padding: 10px 14px;
  background: #ffffff;
}

textarea {
  resize: vertical;
}

.app-frame {
  display: grid;
  grid-template-columns: 84px 280px 1fr;
  min-height: 100vh;
  background: linear-gradient(180deg, #f9fbff 0%, #f4f6fb 30%, #eef1f8 100%);
}

.nav-rail {
  background: #ffffff;
  border-right: 1px solid rgba(15, 23, 42, 0.06);
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 28px 16px;
  gap: 24px;
}

.nav-group {
  display: flex;
  flex-direction: column;
  gap: 16px;
  width: 100%;
  align-items: center;
}

.nav-group.nav-bottom {
  margin-top: auto;
}

.nav-logo {
  width: 48px;
  height: 48px;
  border-radius: 16px;
  background: linear-gradient(135deg, #2563eb, #7c3aed);
  color: #ffffff;
  font-weight: 600;
  letter-spacing: 0.04em;
  display: flex;
  align-items: center;
  justify-content: center;
  box-shadow: 0 18px 30px -18px rgba(37, 99, 235, 0.7);
}

.nav-item {
  width: 48px;
  height: 48px;
  border-radius: 16px;
  color: #64748b;
  background: #f8fafc;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: all 0.2s ease;
}

.nav-item svg {
  width: 22px;
  height: 22px;
}

.nav-item:hover:not(:disabled) {
  color: #2563eb;
  background: rgba(37, 99, 235, 0.08);
}

.nav-item.active {
  background: rgba(37, 99, 235, 0.15);
  color: #2563eb;
  box-shadow: inset 0 0 0 1px rgba(37, 99, 235, 0.2);
}

.workspace-sidebar {
  background: #f9fbff;
  border-right: 1px solid rgba(15, 23, 42, 0.05);
  padding: 32px 24px;
  display: flex;
  flex-direction: column;
  gap: 24px;
}

.sidebar-header h2 {
  margin: 0 0 4px;
  font-size: 20px;
  font-weight: 600;
}

.sidebar-header p {
  margin: 0;
  color: #64748b;
  word-break: break-word;
}

.workspace-form {
  background: #ffffff;
  border-radius: 20px;
  padding: 18px;
  box-shadow: 0 16px 30px -24px rgba(15, 23, 42, 0.3);
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.workspace-form label {
  font-size: 13px;
  font-weight: 600;
  color: #475569;
}

.form-row {
  display: flex;
  gap: 10px;
}

.form-row button {
  min-width: 96px;
  border-radius: 12px;
  background: linear-gradient(135deg, #2563eb, #6366f1);
  color: #ffffff;
  font-weight: 600;
  padding: 10px 16px;
  box-shadow: 0 14px 28px -18px rgba(37, 99, 235, 0.8);
}

.sidebar-error {
  color: #ef4444;
  font-size: 13px;
  margin: 0;
}

.last-workspace {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 13px;
}

.last-workspace code {
  background: rgba(15, 23, 42, 0.06);
  padding: 4px 8px;
  border-radius: 8px;
  font-size: 12px;
}

.last-actions {
  display: flex;
  gap: 10px;
}

.link {
  color: #2563eb;
  background: none;
  padding: 0;
  font-weight: 500;
}

.sidebar-tabs {
  display: flex;
  background: #e7ecff;
  padding: 4px;
  border-radius: 14px;
  gap: 6px;
}

.tab {
  flex: 1;
  border-radius: 10px;
  padding: 8px 12px;
  font-size: 13px;
  font-weight: 600;
  background: transparent;
  color: #475569;
}

.tab.active {
  background: #ffffff;
  color: #2563eb;
  box-shadow: 0 6px 12px -8px rgba(37, 99, 235, 0.6);
}

.tree-section {
  background: #ffffff;
  border-radius: 20px;
  padding: 20px;
  box-shadow: 0 18px 36px -28px rgba(15, 23, 42, 0.4);
  display: flex;
  flex-direction: column;
  gap: 14px;
  max-height: 40vh;
  overflow-y: auto;
}

.tree-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.tree-heading h3 {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
}

.ghost {
  background: rgba(15, 23, 42, 0.05);
  color: #0f172a;
  border-radius: 12px;
  padding: 8px 12px;
  font-weight: 500;
}

.tree-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.tree-item {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
}

.tree-item strong {
  font-size: 14px;
}

.tree-item p {
  margin: 2px 0 0;
  font-size: 12px;
  color: #64748b;
}

.tree-meta {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 12px;
  color: #64748b;
  gap: 12px;
}

.tree-badges {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
}

.sidebar-footer {
  margin-top: auto;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.sidebar-footer .wide {
  width: 100%;
  justify-content: center;
}

.sidebar-status {
  font-size: 12px;
  color: #64748b;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.error-text {
  color: #ef4444;
}

.dashboard {
  padding: 36px 40px 48px;
  display: flex;
  flex-direction: column;
  gap: 32px;
}

.dashboard-top {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 24px;
  flex-wrap: wrap;
}

.hero-copy h1 {
  margin: 0 0 8px;
  font-size: 32px;
  font-weight: 700;
}

.hero-copy p {
  margin: 0;
  max-width: 540px;
  color: #475569;
}

.dashboard-actions {
  display: flex;
  align-items: center;
  gap: 16px;
}

.search-field {
  display: flex;
  align-items: center;
  gap: 10px;
  background: #ffffff;
  border-radius: 18px;
  padding: 10px 16px;
  min-width: 320px;
  box-shadow: 0 18px 34px -26px rgba(15, 23, 42, 0.45);
}

.search-field svg {
  width: 20px;
  height: 20px;
  color: #94a3b8;
}

.search-field input {
  border: none;
  padding: 0;
  flex: 1;
  background: transparent;
}

.primary {
  border-radius: 16px;
  background: linear-gradient(135deg, #2563eb, #6366f1);
  color: #ffffff;
  font-weight: 600;
  padding: 12px 22px;
  box-shadow: 0 16px 32px -20px rgba(37, 99, 235, 0.7);
}

.card {
  background: #ffffff;
  border-radius: 24px;
  padding: 24px;
  box-shadow: 0 28px 48px -34px rgba(15, 23, 42, 0.4);
}

.storage-card header {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 24px;
}

.storage-card h2 {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
}

.storage-card p {
  margin: 6px 0 0;
  color: #475569;
}

.storage-total {
  font-size: 14px;
  font-weight: 600;
  color: #2563eb;
}

.storage-progress {
  margin: 20px 0 12px;
  display: flex;
  border-radius: 16px;
  overflow: hidden;
  height: 18px;
  background: rgba(15, 23, 42, 0.08);
}

.storage-segment {
  flex: var(--segment-flex);
  background: var(--segment-color);
  transition: flex 0.4s ease;
}

.storage-meta {
  font-size: 13px;
  color: #475569;
}

.storage-legend {
  list-style: none;
  padding: 0;
  margin: 16px 0 0;
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
  gap: 12px;
  font-size: 13px;
}

.storage-legend li {
  display: flex;
  align-items: center;
  gap: 8px;
}

.storage-legend strong {
  margin-left: auto;
  font-size: 13px;
}

.storage-legend small {
  color: #94a3b8;
}

.dot {
  width: 10px;
  height: 10px;
  border-radius: 50%;
}

.dashboard-grid {
  display: grid;
  grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
  gap: 28px;
  align-items: flex-start;
}

.section-header h2 {
  margin: 0;
  font-size: 18px;
  font-weight: 600;
}

.section-header p {
  margin: 4px 0 0;
  color: #64748b;
}

.folder-grid {
  margin-top: 20px;
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
  gap: 18px;
}

.folder-card {
  background: linear-gradient(180deg, rgba(255, 255, 255, 0.94), #f9fbff);
  border-radius: 20px;
  padding: 18px;
  display: flex;
  flex-direction: column;
  gap: 14px;
  border: 1px solid rgba(148, 163, 184, 0.14);
  box-shadow: 0 20px 40px -34px rgba(15, 23, 42, 0.5);
}

.folder-card header h3 {
  margin: 0 0 4px;
  font-size: 16px;
  font-weight: 600;
}

.folder-card header small {
  color: #94a3b8;
}

.folder-body {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.folder-size {
  font-weight: 600;
  color: #2563eb;
}

.folder-tags {
  display: flex;
  gap: 6px;
}

.folder-card footer {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
}

.artifact-list {
  margin-top: 24px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.artifact-row {
  display: flex;
  align-items: center;
  background: rgba(255, 255, 255, 0.85);
  border-radius: 18px;
  padding: 14px 16px;
  gap: 16px;
  border: 1px solid rgba(148, 163, 184, 0.16);
}

.artifact-icon {
  width: 44px;
  height: 44px;
  border-radius: 14px;
  background: rgba(37, 99, 235, 0.12);
  color: #2563eb;
  display: flex;
  align-items: center;
  justify-content: center;
  font-weight: 600;
}

.artifact-icon.summary {
  background: rgba(124, 58, 237, 0.12);
  color: #7c3aed;
}

.artifact-icon.deliverable {
  background: rgba(249, 115, 22, 0.12);
  color: #f97316;
}

.artifact-meta {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.artifact-meta strong {
  font-size: 15px;
}

.artifact-meta span {
  color: #64748b;
  font-size: 13px;
}

.artifact-actions {
  display: flex;
  gap: 10px;
  align-items: center;
}

.badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: 999px;
  padding: 4px 10px;
  font-size: 11px;
  font-weight: 600;
  background: rgba(37, 99, 235, 0.12);
  color: #2563eb;
}

.badge-alt {
  background: rgba(14, 184, 135, 0.14);
  color: #0f766e;
}

.badge-tertiary {
  background: rgba(249, 115, 22, 0.16);
  color: #c2410c;
}

.badge-adk {
  background: rgba(168, 85, 247, 0.18);
  color: #7c3aed;
}

.empty-state {
  margin: 0;
  color: #94a3b8;
  text-align: center;
  padding: 12px 0;
}

.summaries-card,
.deliverables-card {
  display: flex;
  flex-direction: column;
  gap: 18px;
}

.summary-list,
.deliverable-list {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.summary-item,
.deliverable-item {
  background: rgba(248, 250, 252, 0.94);
  border-radius: 18px;
  padding: 18px;
  border: 1px solid rgba(148, 163, 184, 0.16);
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.summary-item header,
.deliverable-item header {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 16px;
}

.summary-item h3,
.deliverable-item h3 {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
}

.summary-meta {
  display: flex;
  align-items: center;
  gap: 8px;
  color: #64748b;
  font-size: 12px;
}

.summary-body {
  margin: 0;
  color: #475569;
  line-height: 1.6;
}

.deliverable-preview {
  margin: 0;
  color: #475569;
  white-space: pre-wrap;
  max-height: 180px;
  overflow: hidden;
  mask-image: linear-gradient(180deg, rgba(0, 0, 0, 1) 70%, rgba(0, 0, 0, 0));
}

.workflow-panel .workflow-grid {
  margin-top: 20px;
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 18px;
}

.workflow-stage {
  background: rgba(237, 242, 255, 0.7);
  border-radius: 18px;
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  border: 1px solid rgba(99, 102, 241, 0.18);
}

.workflow-stage h3 {
  margin: 0;
  font-size: 15px;
  font-weight: 600;
}

.workflow-stage ul {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.agent-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 10px;
}

.agent-header code {
  padding: 2px 8px;
  border-radius: 8px;
  background: rgba(37, 99, 235, 0.16);
  color: #2563eb;
  font-size: 12px;
}

.io-block {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12px;
  color: #475569;
}

.io-block ul {
  margin: 0;
  padding-left: 16px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.secondary-column {
  display: flex;
  flex-direction: column;
  gap: 28px;
}

.ingest-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.preview-toggle {
  font-size: 13px;
  color: #475569;
}

.ingest-preview {
  background: rgba(15, 23, 42, 0.04);
  border-radius: 16px;
  padding: 14px;
  border: 1px solid rgba(148, 163, 184, 0.16);
  max-height: 200px;
  overflow: auto;
}

.preview-surface {
  background: #ffffff;
  border-radius: 12px;
  padding: 12px;
  border: 1px dashed rgba(148, 163, 184, 0.4);
  min-height: 80px;
}

.preview-surface .placeholder {
  color: #94a3b8;
}

.ingest-actions {
  display: flex;
  align-items: center;
  gap: 12px;
}

.ingest-actions button {
  border-radius: 14px;
  padding: 10px 20px;
  background: linear-gradient(135deg, #2563eb, #0ea5e9);
  color: #ffffff;
  font-weight: 600;
}

.success {
  color: #0f766e;
  font-size: 13px;
}

.error {
  color: #ef4444;
  font-size: 13px;
}

.insights-list {
  list-style: none;
  margin: 16px 0 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.insights-list li {
  display: flex;
  justify-content: space-between;
  font-size: 14px;
  color: #475569;
}

.insights-list .label {
  font-weight: 500;
}

.info-banner,
.error-banner {
  margin-top: 16px;
  border-radius: 16px;
  padding: 12px 16px;
  font-size: 13px;
}

.info-banner {
  background: rgba(37, 99, 235, 0.12);
  color: #1d4ed8;
}

.error-banner {
  background: rgba(239, 68, 68, 0.12);
  color: #b91c1c;
}

.viewer-overlay {
  position: fixed;
  inset: 0;
  background: rgba(15, 23, 42, 0.45);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 40px;
  z-index: 50;
}

.viewer-modal {
  background: #ffffff;
  border-radius: 20px;
  width: min(960px, 90vw);
  max-height: 80vh;
  display: flex;
  flex-direction: column;
  box-shadow: 0 40px 80px -50px rgba(15, 23, 42, 0.6);
}

.viewer-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 18px 24px;
  border-bottom: 1px solid rgba(15, 23, 42, 0.08);
}

.viewer-meta h3 {
  margin: 0;
  font-size: 18px;
  font-weight: 600;
}

.viewer-meta code {
  display: block;
  margin-top: 4px;
  font-size: 12px;
  color: #64748b;
  word-break: break-word;
}

.viewer-error {
  padding: 20px 24px;
  color: #b91c1c;
}

.viewer-content {
  margin: 0;
  padding: 20px 24px 28px;
  overflow: auto;
  font-family: 'JetBrains Mono', 'Fira Code', ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, 'Liberation Mono', 'Courier New', monospace;
  font-size: 13px;
  line-height: 1.5;
}

@media (max-width: 1260px) {
  .app-frame {
    grid-template-columns: 84px 240px 1fr;
  }

  .dashboard-grid {
    grid-template-columns: 1fr;
  }

  .secondary-column {
    flex-direction: row;
    flex-wrap: wrap;
  }

  .secondary-column .card {
    flex: 1 1 320px;
  }
}

@media (max-width: 960px) {
  .app-frame {
    grid-template-columns: 84px 1fr;
  }

  .workspace-sidebar {
    display: none;
  }

  .dashboard {
    padding: 28px 24px 40px;
  }

  .dashboard-top {
    flex-direction: column;
    align-items: flex-start;
  }

  .dashboard-actions {
    width: 100%;
  }

  .search-field {
    flex: 1;
  }
}
</style>

