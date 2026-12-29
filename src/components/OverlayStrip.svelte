<script lang="ts">
  import { store } from "../lib/store.svelte";
  import type { OverlayPayload } from "../lib/types";

  interface Props {
    payload: OverlayPayload;
    compact?: boolean;
  }

  let { payload, compact = false }: Props = $props();
</script>

<div class="strip" class:compact>
  <div class="slots" style={`grid-template-columns: repeat(${Math.max(1, payload.rewards.length)}, minmax(0, 1fr));`}>
    {#each payload.rewards as reward, idx (idx)}
      <div
        class="slot"
        class:best-plat={reward.best_platinum}
        class:best-duc={reward.best_ducats && !reward.best_platinum}
        class:forma={reward.is_forma}
        class:unmatched={!reward.matched}
      >
        <div class="slot-head">
          {#if reward.best_platinum}
            <span class="tag plat">Лучшее · пл.</span>
          {:else if reward.best_ducats}
            <span class="tag duc">Макс · дук.</span>
          {:else if reward.is_forma}
            <span class="tag muted-tag">Форма</span>
          {:else if !reward.matched}
            <span class="tag err-tag">Не найдено</span>
          {:else}
            <span class="tag muted-tag">Слот {idx + 1}</span>
          {/if}

          {#if reward.vaulted}
            <span class="tag vault">Vault</span>
          {/if}
          {#if reward.slug && (store.inventoryQtyBySlug.get(reward.slug) ?? 0) > 0}
            <span class="tag owned" title="Есть в последнем скане инвентаря (F10)">
              Есть ×{store.inventoryQtyBySlug.get(reward.slug)}
            </span>
          {/if}
        </div>

        <div class="slot-name" title={reward.russian_name || reward.name}>
          {reward.russian_name || reward.name}
        </div>

        {#if reward.matched && !reward.is_forma}
          <div class="slot-metrics num">
            <div class="plat-val">
              {#if reward.platinum !== null}
                <span>{reward.platinum}</span>
                <span class="unit">пл.</span>
              {:else}
                <span class="muted">—</span>
              {/if}
            </div>

            <div class="sub-metrics">
              <span class="gold">{reward.ducats} дук.</span>
              {#if reward.plat_per_100_ducats !== null}
                <span class="dot-sep">·</span>
                <span class="muted">{reward.plat_per_100_ducats} пл/100д</span>
              {/if}
            </div>
          </div>
        {:else if reward.is_forma}
          <div class="slot-metrics">
            <div class="muted" style="font-size: 12px;">Не торгуется</div>
          </div>
        {:else}
          <div class="slot-metrics">
            <div class="muted mono" style="font-size: 11px;">{reward.query}</div>
          </div>
        {/if}
      </div>
    {/each}
  </div>

  {#if !compact}
    <div class="strip-foot">
      <span>Warframe Eye · Реликвии</span>
      <span>F9 скрыть / пересканировать · Esc скрыть</span>
    </div>
  {/if}
</div>

<style>
  .strip {
    width: min(940px, 100%);
    background: rgba(12, 13, 16, 0.9);
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 10px;
    padding: 10px;
    box-shadow: 0 14px 40px rgba(0, 0, 0, 0.65);
    backdrop-filter: blur(10px);
  }

  .strip.compact {
    width: 100%;
    background: var(--bg);
    box-shadow: none;
    backdrop-filter: none;
    border-color: var(--border);
  }

  .slots {
    display: grid;
    gap: 8px;
  }

  .slot {
    background: rgba(23, 26, 32, 0.92);
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 7px;
    padding: 10px 11px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .slot.best-plat {
    border-color: rgba(52, 211, 153, 0.65);
    background: rgba(18, 32, 28, 0.92);
  }

  .slot.best-duc {
    border-color: rgba(217, 181, 102, 0.55);
  }

  .slot.forma,
  .slot.unmatched {
    opacity: 0.72;
  }

  .slot-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .tag {
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    padding: 1px 5px;
    border-radius: 3px;
  }

  .tag.plat {
    color: var(--positive);
    background: rgba(52, 211, 153, 0.15);
  }

  .tag.duc {
    color: var(--gold);
    background: rgba(217, 181, 102, 0.14);
  }

  .tag.vault {
    color: var(--gold);
    border: 1px solid rgba(217, 181, 102, 0.35);
  }

  .tag.owned {
    color: var(--info);
    background: rgba(122, 184, 255, 0.14);
    border: 1px solid rgba(122, 184, 255, 0.32);
  }

  .tag.muted-tag {
    color: var(--text-muted);
    background: rgba(255, 255, 255, 0.05);
  }

  .tag.err-tag {
    color: var(--negative);
    background: rgba(248, 113, 113, 0.12);
  }

  .slot-name {
    font-size: 12px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .slot-metrics {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .plat-val {
    font-size: 20px;
    font-weight: 700;
    line-height: 1.15;
    color: var(--text);
  }

  .slot.best-plat .plat-val {
    color: var(--positive);
  }

  .unit {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-muted);
    margin-left: 3px;
  }

  .sub-metrics {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
  }

  .dot-sep {
    color: var(--text-subtle);
  }

  .strip-foot {
    display: flex;
    justify-content: space-between;
    font-size: 10px;
    color: var(--text-muted);
    margin-top: 8px;
    padding: 0 2px;
  }
</style>
