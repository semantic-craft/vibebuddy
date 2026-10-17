"""Read-only summary of this run's rusage probe files; never changes a baseline."""
from datetime import datetime, timezone
from pathlib import Path
import json
import sys

root = Path(sys.argv[1])
output = Path(sys.argv[2])
samples = json.loads((root / 'residence-hour-samples.json').read_text())
phases = json.loads((root / 'residence-phases-samples.json').read_text())
launch = json.loads((root / 'residence-launch.json').read_text())
first, last = samples[0], samples[-1]
duration = last['time'] - first['time']
cpu = (last['userTimeRaw'] + last['systemTimeRaw'] - first['userTimeRaw'] - first['systemTimeRaw']) * last['timebaseNumer'] / last['timebaseDenom'] / 1e9
gaps = [b['time'] - a['time'] for a, b in zip(samples, samples[1:])]
assert all(s['pid'] == first['pid'] == launch['pid'] for s in samples + phases)
assert all(gap > 0 for gap in gaps)
assert all(b['userTimeRaw'] >= a['userTimeRaw'] and b['systemTimeRaw'] >= a['systemTimeRaw'] for a, b in zip(samples, samples[1:]))

def window(begin, end):
    selected = [s for s in samples if begin * 60 <= s['time'] - first['time'] <= end * 60 + 1]
    if len(selected) < 2:
        return None
    start, finish = selected[0], selected[-1]
    return {
        'actualBeginMinutes': round((start['time'] - first['time']) / 60, 6),
        'actualEndMinutes': round((finish['time'] - first['time']) / 60, 6),
        'startMiB': round(start['footprintBytes'] / 2**20, 6),
        'endMiB': round(finish['footprintBytes'] / 2**20, 6),
        'growthMiB': round((finish['footprintBytes'] - start['footprintBytes']) / 2**20, 6),
        'minMiB': round(min(s['footprintBytes'] for s in selected) / 2**20, 6),
        'maxMiB': round(max(s['footprintBytes'] for s in selected) / 2**20, 6),
    }

summary = {
    'processID': first['pid'],
    'binarySHA256': launch['binarySHA256'],
    'startUTC': datetime.fromtimestamp(first['time'], timezone.utc).isoformat(),
    'endUTC': datetime.fromtimestamp(last['time'], timezone.utc).isoformat(),
    'sampleCount': len(samples),
    'durationSeconds': round(duration, 6),
    'fullHourObserved': duration >= 3600,
    'samePIDAndMonotonicCPU': True,
    'maxSampleGapSeconds': round(max(gaps), 6),
    'cadenceWithin35Seconds': max(gaps) <= 35,
    'cpuSeconds': round(cpu, 6),
    'cpuPercentOfOneCore': round(cpu / duration * 100, 6),
    'probeFirstSampleMiB': round(first['footprintBytes'] / 2**20, 6),
    'probeFirstSampleGrowthMiB': round((last['footprintBytes'] - first['footprintBytes']) / 2**20, 6),
    'endMiB': round(last['footprintBytes'] / 2**20, 6),
    'sampledPeakMiB': round(max(s['footprintBytes'] for s in samples + phases) / 2**20, 6),
    'originalNativeBaselineMiBInterval': [40.2, 40.3],
    'originalBaselineIsRoundedInference': True,
    'endGrowthFromOriginalBaselineMiBInterval': [round(last['footprintBytes'] / 2**20 - 40.3, 6), round(last['footprintBytes'] / 2**20 - 40.2, 6)],
    'thresholdGrowthMiB': 50,
    'diskBytesWritten': last['diskBytesWritten'] - first['diskBytesWritten'],
    'diskBytesAreKernelIOAndNotNativeLogicalWriteBudget': True,
    'warmFiveToSixtyMinutes': window(5, 60),
    'warmTenToSixtyMinutes': window(10, 60),
    'lastThirtyMinutes': window(30, 60),
    'lastTenMinutes': window(50, 60),
}
peak_path = root / 'residence-peak-at-end.json'
if peak_path.exists():
    peak = json.loads(peak_path.read_text())
    assert peak['pid'] == first['pid'] and peak['time'] >= last['time']
    assert peak['lifetimePeakBytes'] >= max(s['footprintBytes'] for s in samples + phases)
    summary['lifetimePeakMiB'] = round(peak['lifetimePeakBytes'] / 2**20, 6)
    summary['lifetimePeakReadUTC'] = datetime.fromtimestamp(peak['time'], timezone.utc).isoformat()
output.mkdir(exist_ok=True)
(output / 'residence-summary.json').write_text(json.dumps(summary, indent=2) + '\n')
combined = [samples[0]] + phases + [s for s in samples[1:] if s['time'] > phases[-1]['time']]
timeline = [{'elapsedMinutes': round((s['time'] - first['time']) / 60, 6), 'footprintMiB': round(s['footprintBytes'] / 2**20, 6)} for s in combined]
(output / 'residence-timeline.json').write_text(json.dumps(timeline, indent=2) + '\n')
print(json.dumps({k: summary[k] for k in ['durationSeconds', 'fullHourObserved', 'endMiB', 'cpuPercentOfOneCore']}))
