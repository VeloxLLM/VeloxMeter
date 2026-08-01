import React from "react";
import ProgressBar from "./ProgressBar.jsx";

// Translate the backend ColorLevel enum name to a CSS class.
function colorClassOf(metric) {
  if (metric.percentage > 90) return "red";
  if (metric.percentage >= 70) return "yellow";
  return "green";
}

export default function ProviderCard({ provider }) {
  const failed = !!provider.error;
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
          {provider.metrics.map((m, i) => {
            const color = colorClassOf(m);
            return (
              <div className="metric" key={i}>
                <div className="metric-name">{m.name}</div>
                <ProgressBar
                  percent={m.percentage}
                  color={color}
                />
                <div className="metric-vals">
                  <span className="used">${m.used.toFixed(2)}</span>
                  <span className="sep"> / </span>
                  <span className="total">${m.total.toFixed(2)}</span>
                  <span className="pct"> {m.percentage.toFixed(1)}%</span>
                </div>
                {m.detail && <div className="metric-detail">{m.detail}</div>}
              </div>
            );
          })}
        </div>
      )}

      <div className="card-foot">
        <span className="method-tag">方式：{provider.method}</span>
      </div>
    </section>
  );
}
