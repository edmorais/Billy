<script lang="ts">
  // Renames a document's file, in its folder. The name is checked again by the backend, which
  // never replaces another file.
  import { untrack } from "svelte";
  import { api, type Doc } from "$lib/api";
  import { openDialog } from "$lib/modal.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    doc: Doc;
    onClose: () => void;
    /** Called with the file's new path once it is renamed. */
    onRenamed: (path: string) => void;
  }

  let { doc, onClose, onRenamed }: Props = $props();

  let dialog: HTMLDialogElement;
  let input: HTMLInputElement;
  // The name without ".pdf", which is kept. It starts as the file's name and is then edited.
  let name = $state(untrack(() => doc.name.replace(/\.pdf$/i, "")));
  let error = $state("");
  let working = $state(false);

  /** Characters Windows does not allow in file names. */
  const FORBIDDEN = /[<>:"/\\|?*\u0000-\u001f]/;
  let problem = $derived(
    !name.trim() ? "The name can't be empty."
    : FORBIDDEN.test(name) ? 'A file name can\'t contain < > : " / \\ | ? or *.'
    : /^(\.|~\$)/.test(name.trim()) ? "A file name can't start with “.” or “~$”."
    : "",
  );
  let unchanged = $derived(`${name.trim()}.pdf` === doc.name || name.trim() === doc.name);

  $effect(() => {
    const close = openDialog(dialog);
    input.focus();
    input.select();
    return close;
  });

  async function rename(event: SubmitEvent) {
    event.preventDefault();
    if (problem || unchanged || working) return;
    working = true;
    error = "";
    try {
      const path = await api.renameDocument(doc.fileId, name.trim());
      onRenamed(path);
      dialog.close();
    } catch (err) {
      error = String(err);
    } finally {
      working = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="rename-title">
  <form onsubmit={rename}>
    <header>
      <h2 id="rename-title">Rename</h2>
      <button type="button" class="icon-btn" aria-label="Close" onclick={() => dialog.close()}><Icon name="x" /></button>
    </header>

    <div class="body">
      <label for="rename-name" class="muted">New name for this file, in its folder</label>
      <div class="row">
        <input id="rename-name" class="field" bind:this={input} bind:value={name} spellcheck="false" autocomplete="off" />
        <span class="ext muted">.pdf</span>
      </div>
      {#if problem && name.trim() !== ""}
        <p class="error" role="alert">{problem}</p>
      {:else if error}
        <p class="error" role="alert">{error}</p>
      {:else}
        <p class="muted hint">Billy keeps the document's favorite, read status, annotations and place in the history.</p>
      {/if}
    </div>

    <footer>
      <button type="button" class="btn" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="btn primary" disabled={!!problem || unchanged || working}>Rename</button>
    </footer>
  </form>
</dialog>

<style>
  dialog {
    width: min(480px, calc(100vw - 48px));
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--bg);
    color: var(--fg);
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.3);
  }

  header,
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 18px;
  }

  footer {
    justify-content: flex-end;
    gap: 8px;
    border-top: 1px solid var(--line);
  }

  h2 {
    margin: 0;
    font-size: 16px;
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0 18px 16px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .row input {
    flex: 1;
    min-width: 0;
  }

  .hint,
  .error {
    margin: 0;
    font-size: 12px;
  }

  .error {
    color: var(--danger);
  }
</style>
