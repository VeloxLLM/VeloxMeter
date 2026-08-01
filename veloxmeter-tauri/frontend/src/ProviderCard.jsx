import React from "react";
import ProgressBar from "./ProgressBar.jsx";

// Translate the backend ColorLevel enum name to a CSS class.
function colorClassOf(quota) {
  if (quota.percentage > 90) return "red";
  if (quota.percentage >= 70) return "yellow";
  return "green";
}

function granularityLabel(q) {
  return q.granularity?.label ?? "default";
}

export default function ProviderCard({ provider }) {
  const failed = !!provider.error;
  // Group quotas by time granularity.
  const groups = {};
  if (!failed) {
    for (const q of provider.quotas) {
      const g = granularityLabel(q);
      (groups[g] ||= []).push(q);
    }
  }

  return (
    <section className={`card ${failed ? "card-failed" : ""}`}>
      <div className="card-head">
        <h2>{provider.name}</h2>
        <span className="card-desc">{provider.description}</span>
      </div>

      {failed ? (
        <div className="card-error">⚠ {provider.error}</div>
      ) : (
        <div className="metrics">
          {Object.entries(groups).map(([g, items]) => (
            <div key={g} className="quota-group">
              <div className="group-title">{g}</div>
              {items.map((q, i) => {
                const color = colorClassOf(q);
                return (
                  <div className="quota" key={i}>
                    <div className="quota-name">{q.name}</div>
                    <ProgressBar percent={q.percentage} color={color} />
                    <div className="vals">
                      <span className="used">{q.used.toFixed(2)}</span>
                      <span className="sep"> / </span>
                      <span className="total">
                        {q.total.toFixed(2)} {q.unit}
                      </span>
                      <span className="pct">{q.percentage.toFixed(1)}%</span>
                    </div>
                  </div>
                );
              })}
            </div>
          ))}
        </div>
      )}

      <div className="card-foot">
        <span className="tag">方式：{provider.method}</span>
        <span className="tag">模式：{provider.mode}</span>
      </div>
    </section>
  );
}
