import React from "react";

function resetLabel(seconds) {
  if (seconds == null) return "";
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const parts = [];
  if (days) parts.push(`${days} 天`);
  if (hours) parts.push(`${hours} 小时`);
  if (!days && minutes) parts.push(`${minutes} 分钟`);
  return `${parts.join(" ") || "不足 1 分钟"}后重置`;
}

export default function ProviderCard({ provider, onEdit }) {
  const failed = Boolean(provider.error) && provider.quotas.length === 0;
  const providerLabel = provider.name === "chatgpt" ? "ChatGPT" : "OpenCode";
  const methodLabel = provider.name === "chatgpt"
    ? (provider.mode === "proxy" ? "API · SOCKS5" : "API")
    : "Cookie";

  return (
    <section className={`card compact-card ${failed ? "card-failed" : ""} ${provider.warning ? "card-warning" : ""}`}>
      <div className="card-head">
        <div>
          <h2>{provider.alias}</h2>
          <span className="card-desc">{providerLabel}</span>
        </div>
        <div className="card-head-actions">
          <span className={provider.warning ? "warning-text" : "method-text"}>
            {provider.warning ? `余额预警 · ${provider.warning_percent}%` : methodLabel}
          </span>
          <button className="card-edit-btn" type="button" onClick={onEdit}>
            编辑
          </button>
        </div>
      </div>

      {!failed && (
        <div className="usage-list">
          {provider.quotas.map((quota, index) => {
            const warning = quota.total > 0 && 100 - quota.percentage <= provider.warning_percent;
            return (
            <div className={`usage-row ${warning ? "usage-row-warning" : ""}`} key={`${quota.name}-${index}`}>
              <span className="usage-name">{quota.name}</span>
              <strong className="usage-value">
                {quota.total > 0 ? `${quota.percentage.toFixed(0)}%` : `$${quota.used.toFixed(2)}`}
              </strong>
              <span className="usage-reset">{resetLabel(quota.reset_in_secs)}</span>
            </div>
          );
          })}
        </div>
      )}

      {provider.error && <div className="card-error">{provider.error}</div>}
      {provider.stale && <div className="stale-note">当前显示上次成功获取的数据</div>}
    </section>
  );
}
