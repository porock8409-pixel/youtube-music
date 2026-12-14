# exp-hidden.sh 로그(exp.log)를 실험별·상태별·프로세스 종류별 CPU%로 요약한다.
#   python summarize-hidden.py <exp.log> [--runs]
# 렌더러 구분: 숨김 상태 작업 집합(ws)이 가장 큰 렌더러 = YouTube, 그 외 ws > 30MB 렌더러 = 미니·가사, 나머지(대기 렌더러) = 기타.
# main 두 개 중 ws가 작은 쪽(먼저 나옴) = 앱 본체(ytmusic-lite.exe), 큰 쪽 = WebView2 브라우저.
import re, sys, statistics as st
from collections import defaultdict
runs = []; cur = None; phase = None; rows = []
def flush():
    global rows
    if cur is not None and phase and rows:
        cur['phases'][phase] = classify(rows)
    rows = []
def classify(rows):
    d = defaultdict(float)
    rend = [r for r in rows if r[0] == 'renderer']
    yt = max(rend, key=lambda r: r[3]) if rend else None
    mains = [r for r in rows if r[0] == 'main']
    for r in rows:
        t, sub, pct, ws = r
        if t == 'main': k = 'app' if r is mains[0] else 'browser'
        elif t == 'renderer': k = 'yt' if r is yt else ('mini' if ws > 30 else 'other')
        elif t == 'gpu-process': k = 'gpu'
        elif t == 'utility' and 'Audio' in sub: k = 'audio'
        elif t == 'utility' and 'Network' in sub: k = 'net'
        else: k = 'other'
        d[k] += pct; d['total'] += pct
    return d
for line in open(sys.argv[1], encoding='utf-8', errors='replace'):
    if line.startswith('== '):
        flush(); cur = {'name': line.split()[1], 'phases': {}, 'sys': []}; runs.append(cur); phase = None
    elif re.match(r'^[bc]-before', line):
        flush(); phase = line[0]
    elif re.match(r'^[bc]-after', line):
        flush(); m = re.search(r'sysCPU ([\d.]+)', line)
        fr = re.search(r'frames\\":(\d+)', line); p = re.search(r'paused\\":(\w+)', line)
        cur.setdefault('info', []).append(f"{line[0]}:sys{m.group(1) if m else '?'} paused={p.group(1) if p else '?'}")
        phase = None
    else:
        m = re.match(r'^\d+\s+(\S+)\s+(.*?)\s+([\d.]+)%\s+ws=([\d,]+)MB', line)
        if m and phase: rows.append((m.group(1), m.group(2), float(m.group(3)), int(m.group(4).replace(',', ''))))
flush()
keys = ['total', 'yt', 'mini', 'browser', 'gpu', 'audio', 'net', 'app', 'other']
if '--runs' in sys.argv:
    for r in runs:
        for ph, d in r['phases'].items():
            print(f"{r['name']:<22} {ph} " + ' '.join(f"{k}={d.get(k,0):.3f}" for k in keys), ' '.join(r.get('info', [])))
groups = defaultdict(lambda: defaultdict(list))
for r in runs:
    g = re.sub(r'-r\d+$', '', r['name'])
    for ph, d in r['phases'].items():
        for k in keys: groups[(g, ph)][k].append(d.get(k, 0))
print(f"{'group':<20} ph  n  " + '  '.join(f"{k:>12}" for k in keys))
for (g, ph), d in groups.items():
    n = len(d['total'])
    cell = lambda xs: f"{st.mean(xs):.3f}" + (f"±{st.stdev(xs):.3f}" if len(xs) > 1 else "      ")
    print(f"{g:<20} {ph}  {n}  " + '  '.join(f"{cell(d[k]):>12}" for k in keys))
