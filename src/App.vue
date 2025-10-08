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
  <main class="shell">
    <header class="hero">
      <div>
        <h1>Universal AI Workspace</h1>
        <p>
          Bootstrap the local knowledge workspace and review the orchestrated agent
          workflow driving the system.
        </p>
      </div>
      <div class="hero-actions">
        <button class="ghost" @click="toggleSettings">
          {{ showSettings ? "Hide Settings" : "Settings" }}
        </button>
        <button class="refresh" :disabled="busy" @click="bootstrapWorkspace">
          {{ busy ? (initialized ? "Refreshing…" : "Preparing…") : "Refresh" }}
        </button>
      </div>
    </header>

    <section v-if="settingsState.last_workspace_root" class="saved-root-inline">
      <span class="label">Workspace</span>
      <code>{{ settingsState.last_workspace_root }}</code>
      <button class="link-button" @click="openPath(settingsState.last_workspace_root)">Open</button>
      <button class="link-button" @click="toggleSettings">Edit</button>
    </section>

    <p v-if="orchestratorMessage" class="success global-feedback">
      {{ orchestratorMessage }}
    </p>
    <p v-if="orchestratorError" class="error global-feedback">
      {{ orchestratorError }}
    </p>

    <section v-if="showSettings" class="panel">
      <h2>Workspace Directory</h2>
      <p class="panel-hint">
        Provide a custom root to initialize an alternate Git repository, or leave
        blank to use the app data directory.
      </p>

      <form class="workspace-form" @submit.prevent="bootstrapWorkspace">
        <label class="form-label" for="workspace-root">Root path (optional)</label>
        <div class="input-row">
          <input
            id="workspace-root"
            v-model="customPath"
            type="text"
            placeholder="/Users/you/projects/universal-workspace"
            :disabled="busy"
          />
          <button type="submit" :disabled="busy">
            {{ busy ? (initialized ? "Refreshing…" : "Preparing…") : "Ensure" }}
          </button>
        </div>
      </form>

      <p v-if="!initialized && busy" class="info">Preparing workspace…</p>
      <p v-if="error" class="error">{{ error }}</p>

      <div v-if="settingsState.last_workspace_root" class="saved-root">
        <span>
          Last saved root
          <code>{{ settingsState.last_workspace_root }}</code>
        </span>
        <div class="saved-root-actions">
          <button class="link-button" @click="openPath(settingsState.last_workspace_root)">
            Open
          </button>
          <button class="link-button" @click="clearSavedRoot">Clear</button>
        </div>
      </div>

      <dl v-if="workspace" class="descriptor">
        <div>
          <dt>Root</dt>
          <dd>{{ workspace.root }}</dd>
        </div>
        <div>
          <dt>Raw Ingestion</dt>
          <dd>{{ workspace.raw_dir }}</dd>
        </div>
        <div>
          <dt>Structured Store</dt>
          <dd>{{ workspace.structured_dir }}</dd>
        </div>
        <div>
          <dt>Summaries</dt>
          <dd>{{ workspace.summaries_dir }}</dd>
        </div>
        <div>
          <dt>Knowledge Graph</dt>
          <dd>{{ workspace.graph_dir }}</dd>
        </div>
        <div>
          <dt>Final Deliverables</dt>
          <dd>{{ workspace.final_dir }}</dd>
        </div>
      </dl>
    </section>

    <section class="panel">
      <header class="panel-heading">
        <div>
          <h2>Raw Ingestion</h2>
          <p class="panel-hint">
            Capture transcripts, chats, or notes as immutable Markdown snapshots in the
            `data/raw` ledger.
          </p>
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
          <div class="preview-surface" v-html="ingestPreviewHtml || '<p class=\'placeholder\'>Nothing to preview yet.</p>'"></div>
        </div>

        <div class="ingest-actions">
          <button type="submit" :disabled="ingestBusy">
            {{ ingestBusy ? "Saving…" : "Ingest Notes" }}
          </button>
          <span v-if="ingestMessage" class="success">{{ ingestMessage }}</span>
          <span v-if="ingestError" class="error">{{ ingestError }}</span>
        </div>
      </form>

      <div class="ingest-history">
        <header>
          <h3>Recent Entries</h3>
          <button class="refresh" :disabled="ingestBusy" @click="loadRawEntries">Reload</button>
        </header>

        <p v-if="rawEntries.length === 0" class="panel-hint">
          No raw entries captured yet. Ingest content to seed the enrichment agents.
        </p>

        <ul v-else class="ingest-list">
          <li v-for="entry in rawEntries" :key="entry.folder">
            <div class="ingest-meta">
              <strong>{{ entry.folder }}</strong>
              <span>Created {{ entry.created_at_human || entry.created_at }}</span>
              <span>Updated {{ entry.modified_at_human || entry.modified_at }}</span>
            </div>
            <div class="ingest-path">
              <code>{{ entry.notes_path }}</code>
              <span>{{ (entry.size / 1024).toFixed(1) }} KB</span>
              <button class="link-button" @click="openPath(entry.notes_path)">Open</button>
            </div>
            <div class="entry-actions">
              <button
                class="secondary"
                :disabled="entryState[entry.folder]?.summarizing"
                @click="runSummarizer(entry.folder)"
              >
                {{ entryState[entry.folder]?.summarizing ? "Summarizing…" : "Generate Summary" }}
              </button>
              <button
                class="secondary"
                :disabled="entryState[entry.folder]?.extracting"
                @click="runKeyConceptExtraction(entry.folder)"
              >
                {{ entryState[entry.folder]?.extracting ? "Extracting…" : "Extract Concepts" }}
              </button>
              <button
                class="secondary"
                :disabled="entryState[entry.folder]?.generating"
                @click="runGenerator(entry.folder)"
              >
                {{ entryState[entry.folder]?.generating ? "Generating…" : "Synthesize Deliverable" }}
              </button>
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
          </li>
        </ul>
      </div>
    </section>

    <section v-if="workflow && showSettings" class="panel">
      <header class="panel-heading">
        <div>
          <h2>Workflow Overview</h2>
          <p class="panel-hint">{{ workflow.description }}</p>
        </div>
        <span class="workflow-label">{{ workflow.label }}</span>
      </header>

      <div class="stage-grid">
        <section v-for="group in stageGroups" :key="group.stage" class="stage-card">
          <h3>{{ group.label }}</h3>
          <article v-for="agent in group.agents" :key="agent.id" class="agent-card">
            <header>
              <h4>{{ agent.name }}</h4>
              <code>{{ agent.id }}</code>
            </header>
            <p>{{ agent.summary }}</p>
            <div class="io-block" v-if="agent.inputs?.length">
              <span>Reads</span>
              <ul>
                <li v-for="spec in agent.inputs" :key="spec.label">
                  <strong>{{ spec.label }}</strong>
                  <code>{{ spec.location }}</code>
                  <small>{{ spec.description }}</small>
                </li>
              </ul>
            </div>
            <div class="io-block" v-if="agent.outputs?.length">
              <span>Writes</span>
              <ul>
                <li v-for="spec in agent.outputs" :key="spec.label">
                  <strong>{{ spec.label }}</strong>
                  <code>{{ spec.location }}</code>
                  <small>{{ spec.description }}</small>
                </li>
              </ul>
            </div>
            <div class="notes" v-if="agent.execution_notes?.length">
              <span>Execution Notes</span>
              <ul>
                <li v-for="note in agent.execution_notes" :key="note">{{ note }}</li>
              </ul>
            </div>
          </article>
        </section>
      </div>
    </section>

    <section v-if="workflow?.transitions?.length && showSettings" class="panel">
      <h2>Workflow Transitions</h2>
      <ul class="transition-list">
        <li v-for="edge in workflow.transitions" :key="`${edge.from}-${edge.to}`">
          <div class="transition-pair">
            <code>{{ edge.from }}</code>
            <span>→</span>
            <code>{{ edge.to }}</code>
          </div>
          <p>{{ edge.description }}</p>
        </li>
      </ul>
    </section>

    <section v-if="summaries.length" class="panel">
      <header class="panel-heading">
        <div>
          <h2>Summaries</h2>
          <p class="panel-hint">
            Layered summaries produced by the summarizer agent. Executive context up top,
            with detailed callouts and action items.
          </p>
        </div>
      </header>
      <div class="summary-grid">
        <article v-for="artifact in summaries" :key="artifact.path" class="summary-card">
          <header>
            <h3>{{ artifact.source_folder }}</h3>
            <div class="card-meta">
              <span>{{ artifact.generated_at }}</span>
              <span v-if="artifact.adk_used" class="badge badge-adk">ADK</span>
            </div>
          </header>
          <section>
            <h4>Executive Summary</h4>
            <p>{{ artifact.summary.executive }}</p>
          </section>
          <section v-if="artifact.summary.detailed.length">
            <h4>Details</h4>
            <ul>
              <li v-for="point in artifact.summary.detailed" :key="point">{{ point }}</li>
            </ul>
          </section>
          <section v-if="artifact.summary.action_items.length">
            <h4>Action Items</h4>
            <ul>
              <li v-for="item in artifact.summary.action_items" :key="item">{{ item }}</li>
            </ul>
          </section>
          <footer>
            <code>{{ artifact.path }}</code>
            <button class="link-button" @click="openPath(artifact.path)">Open</button>
            <button
              v-if="artifact.adk_log_path"
              class="link-button"
              @click="openPath(artifact.adk_log_path)"
            >ADK JSON</button>
          </footer>
        </article>
      </div>
    </section>

    <section v-if="graphDeltas.length" class="panel">
      <header class="panel-heading">
        <div>
          <h2>Knowledge Graph Deltas</h2>
          <p class="panel-hint">
            Entities, relationships, and tags extracted from the raw corpus to power the
            knowledge graph view.
          </p>
        </div>
      </header>
      <div class="graph-grid">
        <article v-for="artifact in graphDeltas" :key="artifact.path" class="graph-card">
          <header>
            <h3>{{ artifact.source_folder }}</h3>
            <div class="card-meta">
              <span>{{ artifact.generated_at }}</span>
              <span v-if="artifact.adk_used" class="badge badge-adk">ADK</span>
            </div>
          </header>
          <section v-if="artifact.tags.length">
            <h4>Tags</h4>
            <p class="tag-strip">
              <span v-for="tag in artifact.tags" :key="tag">#{{ tag }}</span>
            </p>
          </section>
          <section v-if="artifact.entities.length">
            <h4>Entities</h4>
            <ul>
              <li v-for="entity in artifact.entities" :key="entity.name">
                <strong>{{ entity.name }}</strong>
                <small>{{ entity.kind }} · {{ Math.round(entity.confidence * 100) / 100 }}</small>
              </li>
            </ul>
          </section>
          <section v-if="artifact.relationships.length">
            <h4>Relationships</h4>
            <ul>
              <li v-for="relation in artifact.relationships" :key="`${relation.from}-${relation.to}-${relation.description}`">
                <code>{{ relation.from }}</code>
                <span>→</span>
                <code>{{ relation.to }}</code>
                <small>{{ relation.description }}</small>
              </li>
            </ul>
          </section>
          <footer>
            <code>{{ artifact.path }}</code>
            <button class="link-button" @click="openPath(artifact.path)">Open</button>
            <button
              v-if="artifact.adk_log_path"
              class="link-button"
              @click="openPath(artifact.adk_log_path)"
            >ADK JSON</button>
          </footer>
        </article>
      </div>
    </section>

    <section v-if="deliverables.length" class="panel">
      <header class="panel-heading">
        <div>
          <h2>Deliverables</h2>
          <p class="panel-hint">
            Synthesized Markdown outputs produced by the generator agent. Inspect the
            rendered HTML preview or open the Markdown file for review.
          </p>
        </div>
      </header>
      <div class="deliverable-grid">
        <article v-for="artifact in deliverables" :key="artifact.path" class="deliverable-card">
          <header>
            <div class="deliverable-title">
              <h3>{{ artifact.title }}</h3>
              <small>{{ artifact.source_folder }}</small>
            </div>
            <div class="card-meta">
              <span>{{ artifact.generated_at_human || artifact.generated_at }}</span>
              <span v-if="artifact.adk_used" class="badge badge-adk">ADK</span>
            </div>
          </header>
          <section>
            <h4>Markdown</h4>
            <pre class="deliverable-markdown">{{ artifact.markdown }}</pre>
          </section>
          <section>
            <h4>HTML Preview</h4>
            <div class="deliverable-html" v-html="artifact.html"></div>
          </section>
          <footer>
            <code>{{ artifact.path }}</code>
            <button class="link-button" @click="openPath(artifact.path)">Open</button>
            <button
              v-if="artifact.adk_log_path"
              class="link-button"
              @click="openPath(artifact.adk_log_path)"
            >ADK JSON</button>
          </footer>
        </article>
      </div>
    </section>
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
</template>

<style>
:root {
  font-family: "Inter", system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  font-size: 16px;
  line-height: 1.5;
  font-weight: 400;
  color: #0f172a;
  background-color: #f8fafc;
  text-rendering: optimizeLegibility;
  -webkit-font-smoothing: antialiased;
}

body {
  margin: 0;
  background: #f8fafc;
}

.shell {
  min-height: 100vh;
  max-width: 960px;
  margin: 0 auto;
  padding: 40px 24px 64px;
  display: flex;
  flex-direction: column;
  gap: 24px;
}

.hero {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 24px;
  background: #0f172a;
  color: #f8fafc;
  border-radius: 20px;
  box-shadow: 0 20px 45px -30px rgba(15, 23, 42, 0.7);
}

.hero h1 {
  margin: 0 0 12px;
  font-size: 28px;
  line-height: 1.2;
}

.hero p {
  margin: 0;
  max-width: 600px;
  color: rgba(248, 250, 252, 0.86);
}

.hero-actions {
  display: flex;
  gap: 10px;
  align-items: center;
}

.refresh {
  align-self: flex-start;
  border: none;
  border-radius: 12px;
  padding: 10px 18px;
  font-size: 14px;
  font-weight: 600;
  cursor: pointer;
  background: rgba(248, 250, 252, 0.18);
  color: #f8fafc;
  transition: background 0.2s ease, transform 0.2s ease;
}

.refresh:disabled {
  cursor: default;
  opacity: 0.7;
}

.refresh:not(:disabled):hover {
  background: rgba(248, 250, 252, 0.3);
  transform: translateY(-1px);
}

.ghost {
  border: 1px solid rgba(248, 250, 252, 0.4);
  border-radius: 12px;
  padding: 10px 16px;
  background: transparent;
  color: #f8fafc;
  font-size: 14px;
  font-weight: 600;
  cursor: pointer;
  transition: background 0.2s ease, transform 0.2s ease;
}

.ghost:hover {
  background: rgba(248, 250, 252, 0.2);
  transform: translateY(-1px);
}

.saved-root-inline {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
  padding: 12px 16px;
  border-radius: 12px;
  background: #ffffff;
  box-shadow: 0 12px 30px -24px rgba(15, 23, 42, 0.35);
  font-size: 13px;
  color: #1e293b;
}

.saved-root-inline .label {
  font-weight: 600;
  text-transform: uppercase;
  font-size: 12px;
  letter-spacing: 0.05em;
  color: #475569;
}

.saved-root-inline code {
  background: rgba(37, 99, 235, 0.12);
  padding: 2px 8px;
  border-radius: 999px;
}

.panel {
  background: #ffffff;
  border-radius: 18px;
  padding: 24px;
  box-shadow: 0 18px 40px -32px rgba(15, 23, 42, 0.25);
  display: flex;
  flex-direction: column;
  gap: 18px;
}

.panel > header h2 {
  margin: 0;
}

.panel-heading {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 16px;
}

.panel h2 {
  margin: 0;
  font-size: 22px;
  line-height: 1.3;
}

.panel-hint {
  margin: 0;
  color: #475569;
  font-size: 14px;
}

.workflow-label {
  padding: 6px 12px;
  border-radius: 999px;
  font-size: 12px;
  font-weight: 600;
  background: rgba(15, 23, 42, 0.08);
  color: #0f172a;
}

.workspace-form {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.form-label {
  font-size: 13px;
  font-weight: 600;
  color: #1e293b;
}

.input-row {
  display: flex;
  gap: 10px;
}

.input-row input {
  flex: 1;
  border-radius: 12px;
  padding: 12px 14px;
  border: 1px solid rgba(148, 163, 184, 0.6);
  font-size: 14px;
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.input-row input:focus {
  outline: none;
  border-color: #2563eb;
  box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.15);
}

.input-row button {
  border: none;
  border-radius: 12px;
  padding: 12px 18px;
  font-size: 14px;
  font-weight: 600;
  cursor: pointer;
  background: #2563eb;
  color: #f8fafc;
  transition: background 0.2s ease, transform 0.2s ease;
}

.input-row button:disabled {
  cursor: default;
  opacity: 0.7;
}

.input-row button:not(:disabled):hover {
  background: #1d4ed8;
  transform: translateY(-1px);
}

.info {
  margin: 0;
  font-size: 14px;
  color: #2563eb;
}

.error {
  margin: 0;
  font-size: 14px;
  color: #dc2626;
}

.success {
  margin: 0;
  font-size: 14px;
  color: #15803d;
}

.global-feedback {
  padding: 12px 16px;
  border-radius: 12px;
  background: rgba(37, 99, 235, 0.08);
}

.global-feedback.error {
  background: rgba(220, 38, 38, 0.12);
}

.global-feedback.success {
  background: rgba(21, 128, 61, 0.12);
}

.descriptor {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 14px;
}

.descriptor div {
  background: rgba(148, 163, 184, 0.12);
  padding: 12px;
  border-radius: 12px;
}

.descriptor dt {
  margin: 0 0 6px;
  font-weight: 600;
  color: #1e293b;
}

.descriptor dd {
  margin: 0;
  font-size: 13px;
  color: #334155;
  word-break: break-all;
}

.saved-root {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 14px;
  border-radius: 12px;
  background: rgba(37, 99, 235, 0.08);
  font-size: 13px;
  color: #1e293b;
}

.saved-root code {
  background: rgba(37, 99, 235, 0.12);
  padding: 2px 8px;
  border-radius: 999px;
}

.saved-root-actions {
  display: flex;
  gap: 8px;
}

.ingest-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.ingest-form textarea {
  border-radius: 12px;
  border: 1px solid rgba(148, 163, 184, 0.6);
  padding: 12px 14px;
  font-size: 14px;
  resize: vertical;
  min-height: 140px;
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.ingest-form textarea:focus {
  outline: none;
  border-color: #2563eb;
  box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.15);
}

.preview-toggle {
  display: flex;
  justify-content: flex-end;
  font-size: 13px;
  color: #475569;
}

.preview-toggle input {
  margin-right: 6px;
}

.ingest-preview {
  border-radius: 14px;
  border: 1px solid rgba(148, 163, 184, 0.4);
  padding: 14px;
  background: rgba(148, 163, 184, 0.08);
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.ingest-preview h4 {
  margin: 0;
  font-size: 14px;
  color: #1e293b;
}

.preview-surface {
  background: #ffffff;
  border-radius: 12px;
  padding: 12px 14px;
  font-size: 14px;
  color: #0f172a;
  max-height: 260px;
  overflow: auto;
  box-shadow: inset 0 0 0 1px rgba(148, 163, 184, 0.2);
}

.preview-surface .placeholder {
  color: #64748b;
}

.preview-surface h1,
.preview-surface h2,
.preview-surface h3,
.preview-surface h4,
.preview-surface h5,
.preview-surface h6 {
  margin-top: 1em;
  margin-bottom: 0.4em;
}

.preview-surface ul,
.preview-surface ol {
  padding-left: 1.4em;
}

.preview-surface code {
  background: rgba(15, 23, 42, 0.08);
  padding: 2px 4px;
  border-radius: 6px;
}

.preview-surface pre {
  background: rgba(15, 23, 42, 0.12);
  padding: 8px;
  border-radius: 8px;
  overflow: auto;
}

.preview-surface blockquote {
  border-left: 3px solid rgba(37, 99, 235, 0.5);
  margin: 0;
  padding-left: 10px;
  color: #334155;
}

.ingest-actions {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}

.ingest-actions button {
  border: none;
  border-radius: 12px;
  padding: 10px 20px;
  font-size: 14px;
  font-weight: 600;
  cursor: pointer;
  background: #2563eb;
  color: #f8fafc;
  transition: background 0.2s ease, transform 0.2s ease;
}

.ingest-actions button:disabled {
  opacity: 0.7;
  cursor: default;
}

.ingest-actions button:not(:disabled):hover {
  background: #1d4ed8;
  transform: translateY(-1px);
}

.ingest-history {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.ingest-history header {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.ingest-history h3 {
  margin: 0;
  font-size: 18px;
  color: #0f172a;
}

.ingest-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.ingest-list li {
  background: rgba(15, 23, 42, 0.04);
  border-radius: 12px;
  padding: 12px 14px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.ingest-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  font-size: 13px;
  color: #475569;
}

.ingest-meta strong {
  font-size: 14px;
  color: #1e293b;
}

.ingest-path {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 10px;
  font-size: 12px;
  color: #475569;
  flex-wrap: wrap;
}

.entry-actions {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  margin-top: 6px;
}

.secondary {
  border: 1px solid rgba(37, 99, 235, 0.4);
  background: transparent;
  color: #1d4ed8;
  border-radius: 10px;
  padding: 8px 14px;
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
  transition: background 0.2s ease, color 0.2s ease, transform 0.2s ease;
}

.secondary:disabled {
  opacity: 0.6;
  cursor: default;
}

.secondary:not(:disabled):hover {
  background: rgba(37, 99, 235, 0.12);
  color: #1e3a8a;
  transform: translateY(-1px);
}

.link-button {
  border: none;
  background: transparent;
  color: #2563eb;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
  padding: 0 4px;
  transition: color 0.2s ease;
}

.link-button:hover {
  color: #1d4ed8;
}

.badge {
  background: rgba(37, 99, 235, 0.12);
  color: #1d4ed8;
  border-radius: 999px;
  padding: 4px 10px;
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.05em;
}

.badge-alt {
  background: rgba(16, 185, 129, 0.16);
  color: #047857;
}

.badge-tertiary {
  background: rgba(244, 114, 182, 0.16);
  color: #be185d;
}

.badge-adk {
  background: rgba(59, 130, 246, 0.16);
  color: #1d4ed8;
}

.viewer-overlay {
  position: fixed;
  inset: 0;
  background: rgba(15, 23, 42, 0.55);
  backdrop-filter: blur(6px);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  z-index: 999;
}

.viewer-modal {
  background: #ffffff;
  border-radius: 16px;
  width: min(900px, 90vw);
  max-height: 80vh;
  display: flex;
  flex-direction: column;
  box-shadow: 0 30px 70px -40px rgba(15, 23, 42, 0.6);
}

.viewer-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 20px 24px;
  border-bottom: 1px solid rgba(148, 163, 184, 0.35);
}

.viewer-meta {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.viewer-meta h3 {
  margin: 0;
  font-size: 18px;
  color: #0f172a;
}

.viewer-meta code {
  background: rgba(37, 99, 235, 0.12);
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 12px;
  color: #1d4ed8;
}

.viewer-content {
  margin: 0;
  padding: 20px 24px;
  overflow: auto;
  font-family: "JetBrains Mono", "SFMono-Regular", Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace;
  font-size: 13px;
  line-height: 1.6;
  color: #0f172a;
  white-space: pre-wrap;
}

.viewer-error {
  padding: 20px 24px;
  color: #dc2626;
}

.stage-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
  gap: 18px;
}

.stage-card {
  background: rgba(15, 23, 42, 0.04);
  border-radius: 16px;
  padding: 18px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.stage-card h3 {
  margin: 0;
  font-size: 18px;
  color: #0f172a;
}

.agent-card {
  background: #ffffff;
  border-radius: 14px;
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  box-shadow: inset 0 0 0 1px rgba(148, 163, 184, 0.2);
}

.agent-card header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
}

.agent-card h4 {
  margin: 0;
  font-size: 16px;
  color: #1e293b;
}

.agent-card code {
  background: rgba(37, 99, 235, 0.1);
  color: #1d4ed8;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 12px;
}

.agent-card p {
  margin: 0;
  font-size: 14px;
  color: #334155;
}

.io-block {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.io-block span {
  font-size: 12px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: #475569;
}

.io-block ul,
.notes ul {
  margin: 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.io-block li,
.notes li {
  font-size: 13px;
  color: #475569;
  line-height: 1.4;
}

.io-block li code {
  display: inline-block;
  margin: 4px 0;
}

.io-block li small {
  display: block;
  color: #64748b;
}

.notes span {
  font-size: 12px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: #475569;
}

.transition-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.transition-list li {
  background: rgba(15, 23, 42, 0.04);
  border-radius: 14px;
  padding: 14px 16px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.transition-pair {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 13px;
  color: #1e293b;
}

.transition-pair code {
  background: rgba(37, 99, 235, 0.1);
  color: #1d4ed8;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 12px;
}

.transition-list p {
  margin: 0;
  font-size: 13px;
  color: #475569;
}

.summary-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
  gap: 18px;
}

.summary-card {
  background: rgba(15, 23, 42, 0.04);
  border-radius: 16px;
  padding: 18px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.summary-card header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
}
.card-meta {
  display: flex;
  align-items: center;
  gap: 8px;
}

.summary-card h3 {
  margin: 0;
  font-size: 18px;
}

.summary-card h4 {
  margin: 0 0 6px;
  font-size: 15px;
  color: #1e293b;
}

.summary-card ul {
  margin: 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 13px;
  color: #475569;
}

.summary-card footer {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: #475569;
}

.graph-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
  gap: 18px;
}

.graph-card {
  background: rgba(15, 23, 42, 0.04);
  border-radius: 16px;
  padding: 18px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.graph-card header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
}

.graph-card h3 {
  margin: 0;
  font-size: 18px;
}

.graph-card h4 {
  margin: 0 0 6px;
  font-size: 15px;
  color: #1e293b;
}

.graph-card ul {
  margin: 0;
  padding-left: 16px;
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 13px;
  color: #475569;
}

.graph-card ul li {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.graph-card ul li code {
  background: rgba(37, 99, 235, 0.1);
  color: #1d4ed8;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 12px;
  align-self: flex-start;
}

.graph-card ul li span {
  font-size: 12px;
  color: #475569;
}

.graph-card ul li small {
  font-size: 12px;
  color: #64748b;
}

.graph-card footer {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: #475569;
}

.tag-strip {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  font-size: 13px;
  color: #0f172a;
}

.tag-strip span {
  background: rgba(16, 185, 129, 0.18);
  color: #047857;
  border-radius: 999px;
  padding: 4px 10px;
  font-weight: 600;
  letter-spacing: 0.04em;
}

.deliverable-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
  gap: 18px;
}

.deliverable-card {
  background: rgba(15, 23, 42, 0.04);
  border-radius: 16px;
  padding: 18px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.deliverable-card header {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 12px;
}

.deliverable-title h3 {
  margin: 0;
  font-size: 18px;
  color: #0f172a;
}

.deliverable-title small {
  display: block;
  font-size: 12px;
  color: #64748b;
}

.deliverable-card h4 {
  margin: 0 0 6px;
  font-size: 15px;
  color: #1e293b;
}

.deliverable-markdown {
  max-height: 220px;
  overflow: auto;
  background: rgba(15, 23, 42, 0.06);
  padding: 12px;
  border-radius: 12px;
  font-size: 13px;
  line-height: 1.45;
  color: #0f172a;
}

.deliverable-html {
  max-height: 220px;
  overflow: auto;
  background: rgba(37, 99, 235, 0.05);
  padding: 12px;
  border-radius: 12px;
  font-size: 13px;
  color: #111827;
}

.deliverable-card footer {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: #475569;
}

@media (max-width: 720px) {
  .shell {
    padding: 24px 16px 48px;
  }

  .hero {
    flex-direction: column;
  }

  .hero-actions {
    width: 100%;
    flex-direction: column;
  }

  .ghost,
  .refresh {
    width: 100%;
  }

  .input-row {
    flex-direction: column;
  }

  .input-row button {
    width: 100%;
  }

  .ingest-actions {
    flex-direction: column;
    align-items: stretch;
  }

  .ingest-path {
    flex-direction: column;
    align-items: flex-start;
  }

  .saved-root-inline {
    flex-direction: column;
    align-items: flex-start;
  }
}
</style>
