import React from "react";

// 10-segment progress bar with color levels (green / yellow / red).
const SEGMENTS = 10;

export default function ProgressBar({ percent, color }) {
  const filled = Math.round((percent / 100) * SEGMENTS);
  const blocks = [];
  for (let i = 0; i < SEGMENTS; i++) {
    blocks.push(
      <span
        key={i}
        className={`seg ${i < filled ? color : "empty"}`}
      />
    );
  }
  return (
    <div className="progress" role="progressbar" aria-valuenow={percent}>
      <span className="bracket">[</span>
      {blocks}
      <span className="bracket">]</span>
    </div>
  );
}
