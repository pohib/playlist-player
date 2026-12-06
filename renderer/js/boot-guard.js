'use strict';

// Не оставляем пользователю пустое окно при ошибке загрузки ES-модулей
// или необработанном исключении в renderer-процессе.
(() => {
  let failed = false;
  const panel = document.createElement('section');
  panel.className = 'boot-error';
  panel.hidden = true;
  panel.innerHTML = '<div class="boot-error-card"><div class="boot-error-mark">!</div><h1>Не удалось запустить Playlist Player</h1><p class="boot-error-message"></p><details><summary>Технические подробности</summary><pre></pre></details><div class="boot-error-actions"><button type="button" class="boot-copy">Копировать диагностику</button><button type="button" class="boot-reload">Перезапустить приложение</button></div></div>';
  document.addEventListener('DOMContentLoaded', () => document.body.append(panel), { once: true });

  const show = (title, detail) => {
    if (failed) return;
    failed = true;
    const message = detail instanceof Error ? (detail.stack || detail.message) : String(detail || 'Неизвестная ошибка');
    panel.querySelector('.boot-error-message').textContent = title;
    panel.querySelector('pre').textContent = message;
    if (document.body) document.body.append(panel);
    panel.hidden = false;
  };

  window.__playlistBootReady = () => { panel.hidden = true; };
  window.__playlistBootFailed = (error) => show('Произошла ошибка при инициализации интерфейса.', error);
  window.addEventListener('error', (event) => {
    const location = event.filename
      ? `\\nФайл: ${event.filename}\\nСтрока: ${event.lineno || '?'}\\nСтолбец: ${event.colno || '?'}`
      : '';
    const stack = event.error?.stack || event.message || 'Неизвестная ошибка';
    show(event.message || 'Ошибка загрузки интерфейса.', `${stack}${location}`);
  });
  window.addEventListener('unhandledrejection', (event) => {
    show('Необработанная ошибка при запуске приложения.', event.reason);
  });
  window.addEventListener('DOMContentLoaded', () => {
    document.querySelector('#app-module')?.addEventListener('error', () => {
      show('Не удалось загрузить модуль интерфейса. Проверьте целостность установки.', 'renderer/js/app.js или один из импортируемых модулей не загрузился.\nОткройте консоль разработчика для дополнительной диагностики.');
    });
    panel.querySelector('.boot-copy')?.addEventListener('click', async () => {
      const text = [panel.querySelector('.boot-error-message').textContent, panel.querySelector('pre').textContent].join('\n\n');
      try { await navigator.clipboard.writeText(text); } catch { panel.querySelector('pre').focus(); }
    });
    panel.querySelector('.boot-reload')?.addEventListener('click', () => location.reload());
  }, { once: true });
})();
