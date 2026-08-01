import React, { useState, useEffect } from "react";
import { getConfig, saveConfig } from "./api.js";

function modeKindOf(cfg) {
  if (!cfg.execution_mode) return "local";
  if (cfg.execution_mode.kind) return cfg.execution_mode.kind;
  if (cfg.execution_mode.Proxy) return "proxy";
  if (cfg.execution_mode.Ssh) return "ssh";
  return "local";
}

export default function SettingsModal({ onClose, onSaved }) {
  const [mode, setMode] = useState("local");
  const [interval, setInterval] = useState(300);
  const [proxyUrl, setProxyUrl] = useState("");
  const [sshHost, setSshHost] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    getConfig()
      .then((cfg) => {
        setMode(modeKindOf(cfg));
        setInterval(cfg.refresh_interval_secs || 300);
        if (cfg.execution_mode?.Proxy?.url) setProxyUrl(cfg.execution_mode.Proxy.url);
        if (cfg.execution_mode?.Ssh?.host) setSshHost(cfg.execution_mode.Ssh.host);
      })
      .catch(() => {});
  }, []);

  const handleSave = async () => {
    setSaving(true);
    try {
      await saveConfig({
        execution_mode_kind: mode,
        refresh_interval_secs: Number(interval),
      });
      onSaved();
      onClose();
    } catch (e) {
      alert("保存失败：" + e.message);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="settings open" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h3>设置</h3>
        <div className="field">
          <label>执行模式 (Execution Mode)</label>
          <select value={mode} onChange={(e) => setMode(e.target.value)}>
            <option value="local">Local</option>
            <option value="proxy">Proxy</option>
            <option value="ssh">SSH</option>
          </select>
        </div>
        {mode === "proxy" && (
          <div className="field">
            <label>Proxy URL</label>
            <input
              value={proxyUrl}
              onChange={(e) => setProxyUrl(e.target.value)}
              placeholder="http://127.0.0.1:7890"
            />
          </div>
        )}
        {mode === "ssh" && (
          <div className="field">
            <label>SSH Host</label>
            <input
              value={sshHost}
              onChange={(e) => setSshHost(e.target.value)}
              placeholder="192.168.1.10"
            />
          </div>
        )}
        <div className="field">
          <label>刷新间隔 (秒)</label>
          <input
            type="number"
            value={interval}
            onChange={(e) => setInterval(e.target.value)}
          />
        </div>
        <div className="modal-actions">
          <button className="ghost-btn" onClick={onClose}>
            取消
          </button>
          <button onClick={handleSave} disabled={saving}>
            {saving ? "保存中…" : "保存"}
          </button>
        </div>
      </div>
    </div>
  );
}
