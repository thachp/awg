import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import './styles.css';

type View = 'all' | 'pain' | 'bp';
type Quantity = { value: number; unit: string };
type DemoObservation = {
  resourceType: 'Observation';
  id: string;
  effectiveDateTime: string;
  valueQuantity?: Quantity;
  bodySite?: { text: string };
  component?: Array<{ valueQuantity: Quantity }>;
};
type DemoCondition = {
  resourceType: 'Condition'; id: string; code: { text: string };
  verificationStatus: { coding: Array<{ code: string }> };
};
type DemoRecord = DemoObservation | DemoCondition | { resourceType: 'Patient'; id: string };
type Bundle = { resourceType: 'Bundle'; entry: Array<{ resource: DemoRecord }> };

function BarChart({ values, max, label }: {values: number[]; max: number; label: string}) {
  return <div className="chart"><svg viewBox="0 0 240 54" role="img" aria-label={label + ': ' + values.join(', ')}>
    {values.map((value, index) => {
      const h = Math.max(3, Math.min(54, value / max * 54));
      return <rect key={index} x={index * 39} y={54 - h} width="25" height={h} rx="4"><title>{value}</title></rect>;
    })}
  </svg></div>;
}

function Row({ title, detail, status }: { title: string; detail: string; status: string }) {
  return <div className="row"><div><strong>{title}</strong><small>{detail}</small></div><span className="status">{status}</span></div>;
}

function App() {
  const [view, setView] = useState<View>('all');
  const [records, setRecords] = useState<DemoRecord[]>([]);
  const [error, setError] = useState(false);
  const [loading, setLoading] = useState(true);
  useEffect(() => {
    const abort = new AbortController();
    fetch('/api/demo/records', { signal: abort.signal, cache: 'no-store' })
      .then(res => { if (!res.ok) throw Error('Preview API unavailable'); return res.json() as Promise<Bundle>; })
      .then(bundle => {
        if (bundle.resourceType !== 'Bundle' || !Array.isArray(bundle.entry)) throw Error('Invalid sample bundle');
        setRecords(bundle.entry.map(entry => entry.resource));
        setLoading(false);
      })
      .catch(e => { if (!abort.signal.aborted) { console.error('Sample load failed', e); setError(true); setLoading(false); } });
    return () => abort.abort();
  }, []);
  const conditions = records.filter((r): r is DemoCondition => r.resourceType === 'Condition');
  const obs = records.filter((r): r is DemoObservation => r.resourceType === 'Observation').sort((a,b) => a.effectiveDateTime.localeCompare(b.effectiveDateTime));
  const pain = obs.filter(r => r.valueQuantity !== undefined);
  const bp = obs.filter(r => r.component !== undefined);
  const latestPain = pain.at(-1)?.valueQuantity?.value;
  const latestBp = bp.at(-1)?.component?.map(c => c.valueQuantity.value).join('/');
  const filtered = obs.slice().reverse().filter(r => view === 'all' || (view === 'pain' && r.valueQuantity) || (view === 'bp' && r.component));
  return <>
    <header><div className="brand"><div className="logo" aria-hidden="true">a<span>.</span></div><div><strong>AWG</strong><small>A Wellness Guide</small></div></div><nav aria-label="Primary navigation"><a href="#overview">Overview</a><a href="#conditions">Conditions</a><a href="#timeline">Timeline</a></nav><span className="badge">Demo</span></header>
    <main>
      <p className="notice"><strong>Private health journal · Preview</strong> Fictional example data. Registration, recording, imports and sharing are disabled. MCP only exposes this fixed fictional dataset. Do not enter real health information.</p>
      <section id="overview"><p className="eyebrow">YOUR HEALTH, IN CONTEXT</p><h1>Your day, one record at a time.</h1><p className="sub">A quiet, personal space to understand your symptoms, measurements and care over time.</p>
        <div className="toolbar"><h2>Health overview</h2><label htmlFor="view">Tracking view</label><select id="view" value={view} onChange={e => setView(e.target.value as View)}><option value="all">All conditions</option><option value="pain">Endometriosis</option><option value="bp">Hypertension</option></select></div>
        {error && <p role="alert" className="error">Unable to load the synthetic dataset. Please refresh.</p>}
        {loading && <p role="status" className="loading">Loading sample data…</p>}
        {!loading && !error && <div className="cards">
          {view !== 'bp' && <article className="card"><p>Recent pain</p><h3>{latestPain === undefined ? '—' : latestPain + ' / 10'}</h3><small>0–10 scale · latest example</small><BarChart values={pain.map(r => r.valueQuantity!.value)} max={10} label="Recent pain scores"/></article>}
          {view !== 'pain' && <article className="card"><p>Blood pressure</p><h3>{latestBp ?? '—'}</h3><small>mmHg · latest example</small><BarChart values={bp.map(r => r.component![0].valueQuantity.value)} max={160} label="Recent systolic readings"/></article>}
          <article className="card"><p>Conditions</p><h3>{conditions.length}</h3><small>Track confirmed and suspected separately.</small><div className="hint">A clearer picture for your next appointment.</div></article>
        </div>}
      </section>
      <section id="conditions"><h2>Conditions</h2><div className="list">{conditions.map(r => <Row key={r.id} title={r.code.text} detail="Fictional sample condition" status={r.verificationStatus.coding[0]?.code ?? 'Unspecified'}/>)}</div></section>
      <section id="timeline"><div className="toolbar"><h2>Health timeline</h2><a className="button" href="/api/demo/records">View sample FHIR</a></div><div className="list" aria-live="polite">{filtered.map(r => {
        const date = new Date(r.effectiveDateTime).toLocaleString('en-US',{timeZone:'America/Los_Angeles',dateStyle:'medium',timeStyle:'short'});
        const label = r.valueQuantity ? 'Pain · ' + (r.bodySite?.text ?? 'Location unknown') : 'Blood pressure';
        const value = r.valueQuantity ? r.valueQuantity.value + '/10' : r.component?.map(c => c.valueQuantity.value).join('/') + ' mmHg';
        return <Row key={r.id} title={label} detail={date} status={value}/>;
      })}</div></section>
      <footer>AWG · A Wellness Guide <span>© 2026 · Synthetic preview</span><a href="https://github.com/thachp/awg">Source</a></footer>
    </main>
  </>;
}
const container = document.getElementById('root');
if (container) createRoot(container).render(<StrictMode><App/></StrictMode>);
