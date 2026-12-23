"""Publish reviewed work product for the Job's Membrane conversation corpus.

The document skill owns conversion; the SDK owns ingestion and retrieval.
Only named report outputs are subjects, never the case audit or model receipts.
"""

from mn_docs_to_markdown_skill import publish_run_reports


REPORTS = ("run_summary.md", "final_report.md", "evidence_appendix.md", "graph_appendix.md", "transaction_appendix.md")


def publish_outputs(context, *, output_folder=None):
    if not output_folder:
        return []
    # The retained run directory names the subject, so a repeat reuses its records.
    run = context.store.run_dir
    return publish_run_reports(REPORTS, run_dir=run, output_dir=output_folder, run_key=run.name)
