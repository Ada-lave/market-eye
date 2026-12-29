<script lang="ts">
  import type { StatusToastTone } from "../lib/types";

  interface Props {
    title: string;
    body: string;
    tone: StatusToastTone;
    durationSeconds: number;
  }

  let { title, body, tone, durationSeconds }: Props = $props();
</script>

<div class={`status-toast ${tone}`}>
  <div class="head">
    <span class="dot"></span>
    <span class="title">{title}</span>
  </div>
  <div class="body">{body}</div>
  <div class="progress-track">
    <div
      class="progress-bar"
      style={`animation-duration: ${Math.max(1, durationSeconds)}s;`}
    ></div>
  </div>
</div>

<style>
  .status-toast {
    width: 344px;
    background: rgba(12, 13, 16, 0.94);
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-left: 3px solid var(--info);
    border-radius: 8px;
    padding: 9px 12px 10px;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.6);
    backdrop-filter: blur(10px);
    display: flex;
    flex-direction: column;
    gap: 4px;
    overflow: hidden;
    position: relative;
    animation: slideIn 0.14s ease-out;
  }

  .status-toast.success {
    border-left-color: var(--positive);
  }

  .status-toast.error {
    border-left-color: var(--negative);
  }

  @keyframes slideIn {
    from {
      opacity: 0;
      transform: translateX(12px);
    }
    to {
      opacity: 1;
      transform: translateX(0);
    }
  }

  .head {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--info);
    flex-shrink: 0;
  }

  .status-toast.success .dot {
    background: var(--positive);
  }

  .status-toast.error .dot {
    background: var(--negative);
  }

  .title {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text);
  }

  .body {
    font-size: 12px;
    color: var(--text-muted);
    line-height: 1.35;
  }

  .progress-track {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    background: rgba(255, 255, 255, 0.06);
  }

  .progress-bar {
    height: 100%;
    background: rgba(255, 255, 255, 0.3);
    transform-origin: left;
    animation-name: shrink;
    animation-timing-function: linear;
    animation-fill-mode: forwards;
  }

  @keyframes shrink {
    from {
      transform: scaleX(1);
    }
    to {
      transform: scaleX(0);
    }
  }
</style>
