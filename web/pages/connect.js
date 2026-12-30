document.addEventListener('click', async (event) => {
  const button = event.target.closest('button[data-copy]');
  if (!button) return;
  const field = document.getElementById(button.dataset.copy);
  const status = document.getElementById('copy-status');
  if (!field || !status) return;
  try {
    await navigator.clipboard.writeText(field.value);
    status.textContent = button.dataset.copy === 'setup-prompt' ? 'Setup message copied. Paste it into your assistant.' : 'Connection address copied.';
  } catch {
    field.focus();
    field.select();
    status.textContent = 'Text selected. Use your device’s Copy command.';
  }
});
