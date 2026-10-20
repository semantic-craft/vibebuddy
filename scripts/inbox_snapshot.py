"""Reads an isolated Sonori data folder's reports for the acceptance scripts.

Reports live in memory only (no history); a `--hook-preview` instance mirrors them into
`hook-preview-status.json` on every change. Returns `(snapshot, bodies)`: `snapshot` has
`reports` (id, nativeID, source, agent.source, text, playback, summary, failure) and `queue`
(report IDs); `bodies` is [{id, text, requirementContext}]. Read-only."""
import json
from pathlib import Path


def load(directory):
    status = json.loads((Path(directory) / 'hook-preview-status.json').read_text())
    if 'reportList' not in status:
        raise ValueError('hook-preview-status.json has no report list yet')
    reports = [dict(item, agent={'source': item['source']}) for item in status['reportList']]
    bodies = [{'id': item['id'], 'text': item['text'], 'requirementContext': item.get('requirementContext')} for item in reports]
    snapshot = {'reports': reports, 'queue': status.get('queueList', []), 'processID': status['processID']}
    return snapshot, bodies
