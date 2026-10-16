"""Reads an isolated Sonori data folder's inbox for the acceptance scripts.

The App stores the inbox in `inbox.sqlite` (#137); a folder that has not been
migrated still holds the v4 JSON manifest. Returns `(snapshot, bodies)` in the
v4 shape: `snapshot` has `reports`/`agents`/`queue`/`connections`, report bodies
are in `bodies` ([{id, text, requirementContext}]). Read-only."""
import json
import sqlite3
from pathlib import Path


def load(directory):
    directory = Path(directory)
    database = directory / 'inbox.sqlite'
    if database.exists():
        connection = sqlite3.connect(f'file:{database}?mode=ro', uri=True)
        try:
            row = connection.execute("SELECT value FROM settings WHERE key='snapshot'").fetchone()
            if row is None:
                raise FileNotFoundError(f'{database} is not initialized yet')
            snapshot = json.loads(row[0])
            reports, bodies = [], []
            for report_id, metadata, text, context in connection.execute(
                    'SELECT r.id, r.metadata, b.text, b.requirement_context FROM reports r '
                    'JOIN report_bodies b ON b.seq = r.seq ORDER BY r.position'):
                reports.append(json.loads(metadata))
                bodies.append({'id': report_id, 'text': text, 'requirementContext': context})
            texts = {body['id']: body['text'] for body in bodies}
            queue = []
            for (job,) in connection.execute('SELECT job FROM queue ORDER BY position'):
                job = json.loads(job)
                if job.pop('textFromReport', None):
                    job['text'] = texts.get(job['reportID'], '')
                queue.append(job)
            snapshot['reports'] = reports
            snapshot['queue'] = queue
            snapshot['agents'] = [json.loads(p) for (p,) in connection.execute('SELECT profile FROM agents ORDER BY position')]
            snapshot['connections'] = [json.loads(c) for (c,) in connection.execute('SELECT connection FROM connections ORDER BY position')]
            if snapshot.get('sourceReportAliases') is not None:
                snapshot['sourceReportAliases'] = dict(connection.execute('SELECT alias, target FROM report_aliases'))
            return snapshot, bodies
        finally:
            connection.close()
    manifest = json.loads((directory / 'inbox-v1.json').read_text())
    if manifest.get('version') != 4:
        return manifest, [{'id': r['id'], 'text': r['text'], 'requirementContext': r.get('requirementContext')} for r in manifest.get('reports', [])]
    return manifest['snapshot'], json.loads((directory / manifest['bodies']).read_text())
