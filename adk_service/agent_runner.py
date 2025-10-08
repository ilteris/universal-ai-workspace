#!/usr/bin/env python3
"""CLI bridge between Tauri and Google Agent Development Kit agents.

The script expects the ADK Python package (`google-adk`) to be installed in the
active environment. It invokes purpose-built agents to summarize notes,
extract key concepts, or synthesize Markdown deliverables. If ADK is
unavailable or a request fails, the script returns an error payload so the
Rust layer can fall back to heuristic processing.
"""
from __future__ import annotations

import argparse
import asyncio
import json
import os
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Optional

try:
    from google.adk.agents import Agent
    from google.adk.agents.run_config import RunConfig
    from google.adk.runners import Runner
    from google.adk.sessions import InMemorySessionService
    from google.genai import types as genai_types
    from pydantic import BaseModel, Field

    ADK_AVAILABLE = True
except Exception as exc:  # pragma: no cover - ADK might not be installed yet.
    ADK_AVAILABLE = False
    ADK_IMPORT_ERROR = exc


@dataclass
class RunnerResult:
    data: Optional[Any] = None
    error: Optional[str] = None


class SummaryOutput(BaseModel):
    executive: str = Field(description="Concise executive summary of the note")
    detailed: list[str] = Field(
        default_factory=list,
        description="Key bullet points (max 8) capturing important details",
    )
    action_items: list[str] = Field(
        default_factory=list,
        description="Actionable next steps expressed as clear, concise tasks",
    )


class ConceptsOutput(BaseModel):
    entities: list[dict[str, Any]] = Field(
        default_factory=list,
        description="Semantic entities surfaced from the note with type + confidence",
    )
    relationships: list[dict[str, Any]] = Field(
        default_factory=list,
        description="Directed relationships between entities",
    )
    tags: list[str] = Field(
        default_factory=list, description="Topic or concept tags (max 15)"
    )


class MarkdownOutput(BaseModel):
    markdown: str = Field(description="Structured Markdown deliverable")


def main() -> None:
    args = parse_args()
    notes_path = Path(args.notes_path)
    if not notes_path.exists():
        emit(error=f"Notes file does not exist: {notes_path}")
        return

    notes = notes_path.read_text(encoding="utf-8")

    if not ADK_AVAILABLE:
        emit(error=f"ADK import failed: {ADK_IMPORT_ERROR}")
        return

    try:
        result = asyncio.run(run_agent(args.agent, notes, notes_path.parent))
        emit(data=result)
    except Exception as exc:  # pragma: no cover
        emit(error=f"Agent execution failed: {exc}")


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Run ADK agents for workspace")
    parser.add_argument(
        "agent",
        choices=("summarizer", "key_concepts", "generator"),
        help="Which agent to execute",
    )
    parser.add_argument("notes_path", help="Path to the normalized Markdown notes")
    return parser.parse_args()


async def run_agent(agent_name: str, notes: str, working_dir: Path) -> Any:
    agent = build_agent(agent_name)
    session_service = InMemorySessionService()
    session = session_service.create_session_sync(
        user_id="workspace-ui", app_name="universal-ai-workspace"
    )
    runner = Runner(
        agent=agent,
        session_service=session_service,
        app_name="universal-ai-workspace",
    )

    content = genai_types.Content(
        role="user",
        parts=[genai_types.Part.from_text(text=notes)],
    )

    events = []
    async for event in runner.run_async(
        new_message=content,
        user_id=session.user_id,
        session_id=session.id,
        run_config=RunConfig(streaming_mode="sse"),
    ):
        events.append(event)

    for event in reversed(events):
        if event.content and event.content.parts:
            for part in event.content.parts:
                if part.text:
                    return json.loads(part.text)
                if part.get("json"):  # pragma: no cover - defensive
                    return part["json"]

    raise RuntimeError("Agent completed without producing structured output")


def build_agent(agent_name: str) -> Agent:
    if agent_name == "summarizer":
        return Agent(
            name="workspace_summarizer",
            model=os.environ.get("ADK_SUMMARIZER_MODEL", "gemini-2.5-flash"),
            instruction=(
                "You analyze meeting transcripts or scratch notes and produce a structured "
                "summary with an executive overview, up to eight detailed bullet points, "
                "and actionable next steps. Respond strictly as JSON matching the provided schema "
                "— no Markdown, no commentary."
            ),
            output_schema=SummaryOutput,
            output_key="summary_output",
        )
    if agent_name == "key_concepts":
        return Agent(
            name="workspace_concepts",
            model=os.environ.get("ADK_CONCEPT_MODEL", "gemini-2.5-flash"),
            instruction=(
                "Extract structured knowledge from the note. Identify named entities with a type "
                "label (person, org, technology, etc.) and a confidence between 0 and 1. "
                "Provide directed relationships summarizing how entities relate, and output up to "
                "15 concise tags representing topics. Respond strictly as JSON matching the schema."
            ),
            output_schema=ConceptsOutput,
            output_key="concept_output",
        )
    if agent_name == "generator":
        return Agent(
            name="workspace_generator",
            model=os.environ.get("ADK_GENERATOR_MODEL", "gemini-2.5-flash"),
            instruction=(
                "You are a technical writer. Turn the provided note into a polished Markdown report "
                "with clear section headers, bullet lists, and call-outs for decisions, blockers, "
                "and next steps. Preserve original intent, infer structure, and keep tone professional. "
                "Respond with raw Markdown string in the schema."
            ),
            output_schema=MarkdownOutput,
            output_key="markdown_output",
        )

    raise ValueError(f"Unsupported agent: {agent_name}")


def emit(*, data: Any | None = None, error: str | None = None) -> None:
    payload = RunnerResult(data=data, error=error)
    json.dump(payload.__dict__, sys.stdout, ensure_ascii=False)
    sys.stdout.write("\n")
    sys.stdout.flush()


if __name__ == "__main__":
    main()
