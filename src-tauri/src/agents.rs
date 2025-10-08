use serde::Serialize;

/// Stage in the orchestrated workflow; informs scheduling and dependencies.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum AgentStage {
    Ingestion,
    ParallelEnrichment,
    Generation,
}

/// Describes the file-based contract an agent either reads from or produces.
#[derive(Debug, Clone, Serialize)]
pub struct AgentIOSpec {
    pub label: &'static str,
    pub description: &'static str,
    pub format: &'static str,
    pub location: &'static str,
}

/// Canonical metadata describing how an agent participates in the workflow.
#[derive(Debug, Clone, Serialize)]
pub struct AgentSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub stage: AgentStage,
    pub summary: &'static str,
    pub inputs: &'static [AgentIOSpec],
    pub outputs: &'static [AgentIOSpec],
    pub execution_notes: &'static [&'static str],
}

/// Declares a directed edge between agents so the orchestrator can enforce ordering.
#[derive(Debug, Clone, Serialize)]
pub struct WorkflowTransition {
    pub from: &'static str,
    pub to: &'static str,
    pub description: &'static str,
}

/// Aggregate of agents and their transitions that defines the default workspace workflow.
#[derive(Debug, Clone, Serialize)]
pub struct WorkflowSpec {
    pub label: &'static str,
    pub description: &'static str,
    pub agents: &'static [AgentSpec],
    pub transitions: &'static [WorkflowTransition],
}

pub const DEFAULT_WORKFLOW: WorkflowSpec = WorkflowSpec {
    label: "universal-ai-workspace",
    description: "Hybrid sequential/parallel workflow for the Universal AI Workspace.",
    agents: &[
        AgentSpec {
            id: "ingestion",
            name: "Ingestion Agent",
            stage: AgentStage::Ingestion,
            summary: "Persists raw knowledge artifacts to the version-controlled data lake.",
            inputs: &[],
            outputs: INGESTION_OUTPUTS,
            execution_notes: &[
                "Normalize inbound payloads (chat, transcript, notes) into Markdown without mutating originals.",
                "Write immutable files under data/raw using timestamped folders for auditability.",
            ],
        },
        AgentSpec {
            id: "summarizer",
            name: "Summarizer Agent",
            stage: AgentStage::ParallelEnrichment,
            summary: "Produces layered summaries to prime downstream synthesis agents.",
            inputs: SUMMARY_INPUTS,
            outputs: SUMMARY_OUTPUTS,
            execution_notes: &[
                "Generate evergreen, update-friendly summaries keyed by source document revision.",
                "Highlight decisions, blockers, and next steps for dashboard consumption.",
            ],
        },
        AgentSpec {
            id: "key-concepts",
            name: "Key Concepts Agent",
            stage: AgentStage::ParallelEnrichment,
            summary: "Extracts entities, relationships, and tags for knowledge graph updates.",
            inputs: KEY_CONCEPTS_INPUTS,
            outputs: KEY_CONCEPTS_OUTPUTS,
            execution_notes: &[
                "Emit structured JSON describing entities, relationships, and confidence scores.",
                "Append incremental updates under data/structured to preserve historical context.",
            ],
        },
        AgentSpec {
            id: "generator",
            name: "Generator Agent",
            stage: AgentStage::Generation,
            summary: "Synthesizes final narratives by blending enriched artifacts into authored deliverables.",
            inputs: GENERATOR_INPUTS,
            outputs: GENERATOR_OUTPUTS,
            execution_notes: &[
                "Respect upstream provenance metadata when citing source files.",
                "Emit diff-friendly Markdown in data/final for Git review and publishing.",
            ],
        },
    ],
    transitions: &[
        WorkflowTransition {
            from: "ingestion",
            to: "summarizer",
            description: "Summaries must reflect the latest ingested raw notes.",
        },
        WorkflowTransition {
            from: "ingestion",
            to: "key-concepts",
            description: "Concept extraction runs on the same normalized raw corpus.",
        },
        WorkflowTransition {
            from: "summarizer",
            to: "generator",
            description: "Generator consumes layered summaries alongside structured metadata.",
        },
        WorkflowTransition {
            from: "key-concepts",
            to: "generator",
            description: "Graph metadata informs generator templates and knowledge navigation outputs.",
        },
    ],
};

const INGESTION_OUTPUTS: &[AgentIOSpec] = &[AgentIOSpec {
    label: "raw_notes",
    description: "Canonical Markdown dumps of transcripts, chats, or free-form input.",
    format: "markdown",
    location: "data/raw/{iso8601_timestamp}/notes.md",
}];

const SUMMARY_INPUTS: &[AgentIOSpec] = &[AgentIOSpec {
    label: "raw_notes",
    description: "Normalized source material captured by the ingestion agent.",
    format: "markdown",
    location: "data/raw/**/notes.md",
}];

const SUMMARY_OUTPUTS: &[AgentIOSpec] = &[AgentIOSpec {
    label: "multi_level_summary",
    description: "Executive, detailed, and action-oriented summaries stored together.",
    format: "json",
    location: "data/structured/summaries/{source_revision}.json",
}];

const KEY_CONCEPTS_INPUTS: &[AgentIOSpec] = &[AgentIOSpec {
    label: "raw_notes",
    description: "Normalized source material captured by the ingestion agent.",
    format: "markdown",
    location: "data/raw/**/notes.md",
}];

const KEY_CONCEPTS_OUTPUTS: &[AgentIOSpec] = &[AgentIOSpec {
    label: "knowledge_graph_delta",
    description: "Entities, relationships, and tags to merge into the knowledge graph store.",
    format: "json",
    location: "data/structured/graph/{source_revision}.json",
}];

const GENERATOR_INPUTS: &[AgentIOSpec] = &[
    AgentIOSpec {
        label: "multi_level_summary",
        description: "Layered summaries produced by the summarizer agent.",
        format: "json",
        location: "data/structured/summaries/{source_revision}.json",
    },
    AgentIOSpec {
        label: "knowledge_graph_delta",
        description: "Graph deltas and concept tags produced by the key concepts agent.",
        format: "json",
        location: "data/structured/graph/{source_revision}.json",
    },
];

const GENERATOR_OUTPUTS: &[AgentIOSpec] = &[AgentIOSpec {
    label: "authored_deliverable",
    description: "Polished Markdown deliverables such as technical briefs or project updates.",
    format: "markdown",
    location: "data/final/{artifact_slug}.md",
}];
