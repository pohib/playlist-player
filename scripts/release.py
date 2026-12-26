#!/usr/bin/env python3
"""Prepare a semantic iOS release from commits since the stable ios-latest tag."""
from __future__ import annotations

import argparse
import os
import re
import subprocess
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROJECT_FILE = ROOT / "project.yml"
CHANGELOG_FILE = ROOT / "CHANGELOG.md"
VERSION_RE = re.compile(r'(?m)^\s*MARKETING_VERSION:\s*[\'"]?(\d+\.\d+\.\d+)[\'"]?\s*$')
CONVENTIONAL_RE = re.compile(
    r"^(?P<type>[a-zA-Z][a-zA-Z0-9_-]*)(?:\([^)]*\))?(?P<breaking>!)?:\s*(?P<subject>.+)$"
)


@dataclass
class Commit:
    subject: str
    body: str


def git(*args: str) -> str:
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def read_version() -> tuple[int, int, int]:
    match = VERSION_RE.search(PROJECT_FILE.read_text(encoding="utf-8"))
    if not match:
        raise SystemExit("Не удалось прочитать MARKETING_VERSION из project.yml")
    configured = tuple(int(part) for part in match.group(1).split("."))

    # release.py updates project.yml only inside the runner workspace. That
    # generated change is not committed back to main, so the latest published
    # version tag must also participate in version selection.
    try:
        tags = git("tag", "--list", "v[0-9]*").splitlines()
    except subprocess.CalledProcessError:
        tags = []
    published = []
    for tag in tags:
        parsed = re.fullmatch(r"v(\d+)\.(\d+)\.(\d+)", tag.strip())
        if parsed:
            published.append(tuple(int(part) for part in parsed.groups()))
    return max([configured, *published])


def version_string(version: tuple[int, int, int]) -> str:
    return ".".join(str(part) for part in version)


def bump_version(version: tuple[int, int, int], level: str) -> tuple[int, int, int]:
    major, minor, patch = version
    if level == "major":
        return major + 1, 0, 0
    if level == "minor":
        return major, minor + 1, 0
    return major, minor, patch + 1


def app_code_changed() -> bool:
    try:
        changed = git("diff", "--name-only", "ios-latest..HEAD").splitlines()
    except subprocess.CalledProcessError:
        # Without the stable tag, fail closed: do not infer a release range.
        return False
    return any(
        path.startswith("Sources/") or path in {"project.yml", "Info.plist"}
        for path in changed
    )


def localize_subject(subject: str, prefix: str, category_hint: str | None = None) -> str:
    """Translate user-facing changes; omit internal or unknown noise instead of inventing notes."""
    normalized = re.sub(r"\s+", " ", subject).strip()
    normalized = re.sub(r"\s*\[skip release\]\s*$", "", normalized, flags=re.IGNORECASE)
    normalized = re.sub(r"\bno-release\b", "", normalized, flags=re.IGNORECASE).strip()
    if not re.search(r"[A-Za-z]", normalized):
        return normalized

    conventional = re.match(
        r"^[a-zA-Z][a-zA-Z0-9_-]*(?:\((?P<scope>[^)]+)\))?(?:!)?:\s*(?P<subject>.+)$",
        normalized,
    )
    if conventional:
        normalized = conventional.group("subject").strip()

    key = normalized.lower().rstrip(".")
    exact = {
        "hide listening overview by default":
            "Блоки статистики и «Недавно прослушанное» по умолчанию выключены; их можно включить в настройках.",
        "default listening display toggles to off":
            "Блоки статистики и «Недавно прослушанное» по умолчанию выключены; их можно включить в настройках.",
        "remove grouped system backgrounds from settings":
            "Экран настроек очищен от стандартных системных подложек.",
        "replace system settings form with glass cards":
            "Экран настроек оформлен фирменными стеклянными карточками вместо стандартной системной формы.",
        "analyze streamed audio spectrum in smaller frames":
            "Оптимизирован анализ аудиоспектра: аудиоданные обрабатываются небольшими кадрами.",
        "interpolate spectrum samples between audio callbacks":
            "Сглажено отображение спектра между обновлениями аудиоданных.",
        "render interpolated spectrum frames at display refresh":
            "Частота обновления спектра синхронизирована с частотой обновления экрана.",
        "avoid spectrum interpolation allocations":
            "Сокращены лишние выделения памяти при обновлении спектра.",
        "interpolate spectrum bars in place":
            "Оптимизировано обновление столбцов спектра без создания промежуточных массивов.",
        "downsample local artwork to display size":
            "Обложки изображений уменьшаются до фактического размера отображения, снижая расход памяти.",
        "pass artwork target size to image cache":
            "Кэш обложек учитывает целевой размер изображения, чтобы не загружать избыточно большие копии.",
        "load recent playlist covers off the main thread":
            "Загрузка обложек недавно открытых плейлистов перенесена в фоновый поток.",
        "compact ios library filters and remove vk profile import":
            "Фильтры библиотеки уплотнены; импорт из профилей VK удалён, оставлены ссылки на публичные плейлисты и отдельные треки.",
        "clear installer error when installation method changes":
            "Сообщение об ошибке установщика скрывается при смене способа установки.",
        "add custom sleep timer duration":
            "Добавлена настройка произвольной длительности таймера сна.",
        "keep changelog and timer ui localized":
            "Возвращена русификация журнала изменений; исправлено отображение таймера.",
        "correct changelog localization pattern":
            "Исправлен шаблон перевода заметок о выпусках на русский язык.",
        "repair queue handling":
            "Исправлена обработка очереди воспроизведения.",
        "throttle spectrum processing and pause idle audio analysis":
            "Снижена нагрузка на iPhone: спектр анализируется реже, а аудиоанализатор отключается на паузе.",
        "isolate playback clock updates from player views":
            "Обновление времени воспроизведения изолировано от основного интерфейса плеера, чтобы не перерисовывать обложку и элементы управления на каждом тике.",
        "downsample and cache remote track artwork":
            "Удалённые обложки уменьшаются до фактического размера отображения и повторно используются из кэша, снижая расход памяти при прокрутке библиотеки.",
        "downsample blur compositing for large artwork backdrops":
            "Оптимизированы размытые подложки обложек: изображения уменьшаются до размытия, снижая нагрузку на графический процессор.",
        "keep adaptive animations smooth under thermal pressure":
            "Сохранена плавность анимаций с адаптивным ограничением частоты обновления при тепловой нагрузке.",
        "add selectable 120 hz spectrum rendering and restore ios ci releases":
            "Добавлена настройка плавности спектра до 120 FPS; восстановлен штатный выпуск iOS-релизов.",
        "batch equalizer spectrum drawing for 120 hz rendering":
            "Оптимизирован рендеринг эквалайзера: столбцы спектра и пиковые маркеры объединены в пакетные команды.",
        "remove release suppression markers from ios versioning":
            "Убраны скрытые флаги, блокировавшие выпуск релизов при изменениях приложения.",
        "reuse spectrum interpolation progress across 120 hz frames":
            "Снижена вычислительная нагрузка при интерполяции спектра на каждом кадре.",
    }
    if key in exact:
        return exact[key]

    # Repeated settings extraction commits describe one structural improvement.
    if re.search(r"settings|settings view|settings form", key):
        if any(word in key for word in ("spotify status", "accent theme", "version label", "update version", "update details")):
            return "Упрощена и стабилизирована отрисовка строк настроек и сведений об обновлении."
        if any(word in key for word in ("extract", "simplify", "type checking", "view builder", "system background")):
            return "Повышена стабильность и упрощена отрисовка экрана настроек."
    if key.startswith(("docs:", "test:", "tests:", "ci:", "chore(release):", "fix(release):", "docs(release):")):
        return ""
    if prefix in {"docs", "doc", "test", "tests", "ci", "build", "release"}:
        return ""
    # Do not publish a fabricated description for an unrecognized English commit.
    return ""


def classify(commit: Commit) -> tuple[str | None, str, str]:
    text = (commit.subject + "\n" + commit.body).strip()
    lowered = text.lower()
    explicit = re.search(r"\bbump\s*:\s*(major|minor|patch)\b", lowered)
    bump_commit = bool(re.match(r"^bump(?:\s|$)", commit.subject.lower()))
    breaking = re.search(r"(?im)^BREAKING CHANGE:", commit.body) or bool(
        re.match(r"^[^:]+!:", commit.subject)
    )
    code_changed = app_code_changed()

    # An explicit bump can intentionally release without app-code changes.
    if not code_changed and not explicit and not bump_commit and not breaking:
        return None, "Changed", ""

    match = CONVENTIONAL_RE.match(commit.subject)
    prefix = match.group("type").lower() if match else ""

    if breaking:
        kind = "major"
    elif explicit:
        kind = explicit.group(1)
    elif bump_commit:
        kind = "patch"
    elif prefix in {
        "fix", "bug", "bugfix", "hotfix", "patch", "perf", "performance",
        "security", "refactor", "revert", "update", "improve", "change",
        "remove", "feat", "feature", "add", "new",
    }:
        kind = "patch"
    elif prefix in {"docs", "doc", "chore", "ci", "test", "tests", "style", "build", "release"}:
        # If application code changed in this commit range, do not let a
        # tooling-oriented subject suppress the required application release.
        kind = "patch" if code_changed else None
    elif re.search(r"\b(feat|feature|add|new)\b|добав|нов(ая|ый|ое|ые)? функция", lowered):
        kind = "minor"
    elif re.search(
        r"\b(fix|bug|bugfix|hotfix|patch|update|improve|refactor|perf|security)\b"
        r"|исправ|улучш|обнов|измен|оптимиз|рефактор",
        lowered,
    ):
        kind = "patch"
    else:
        kind = "patch" if code_changed else None

    if not kind:
        return None, "Changed", ""

    subject = match.group("subject").strip() if match else commit.subject.strip()
    if prefix in {"feat", "feature", "add", "new"} or re.search(r"\b(feat|feature|add|new)\b|добав", lowered):
        category = "Added"
    elif prefix in {"fix", "bug", "bugfix", "hotfix", "patch"} or re.search(r"\b(fix|bug|bugfix|hotfix|patch)\b|исправ", lowered):
        category = "Fixed"
    elif prefix == "security" or "security" in lowered or "безопас" in lowered:
        category = "Security"
    elif prefix == "remove" or "удал" in lowered:
        category = "Removed"
    else:
        category = "Changed"

    return kind, category, localize_subject(commit.subject, prefix, category)


def commits_since_release() -> list[Commit]:
    try:
        raw = git("log", "--no-merges", "--reverse", "--format=%s%x1f%b%x1e", "ios-latest..HEAD")
    except subprocess.CalledProcessError:
        raw = ""
    result = []
    for record in raw.split("\x1e"):
        record = record.strip()
        if record:
            subject, separator, body = record.partition("\x1f")
            result.append(Commit(subject.strip(), body.strip() if separator else ""))
    return result


def pending_release(commits: list[Commit]) -> str | None:
    for commit in commits:
        match = re.match(r"^chore\(release\):\s*v?(\d+\.\d+\.\d+)", commit.subject, re.I)
        if match:
            return match.group(1)
    return None


def prepend_changelog(old: str, notes: str) -> str:
    """Insert release notes after the existing localized top-level heading."""
    heading = re.search(
        r"(?m)^#[ \t]+(?:Changelog|Журнал изменений)[ \t]*$",
        old,
        re.IGNORECASE,
    )
    if not heading:
        raise SystemExit("В CHANGELOG.md не найден заголовок # Changelog или # Журнал изменений")
    title = heading.group(0)
    prefix = old[:heading.start()]
    rest = old[heading.end():].lstrip("\n")
    return prefix + title + "\n\n" + notes.rstrip() + "\n\n" + rest


def changelog_section(version: str, entries: list[tuple[str, str]]) -> str:
    lines = [f"## {version}", ""]
    order = ["Added", "Fixed", "Security", "Changed", "Removed"]
    labels = {
        "Added": "Добавлено",
        "Fixed": "Исправлено",
        "Security": "Безопасность",
        "Changed": "Изменено",
        "Removed": "Удалено",
    }
    for category in order:
        items = list(dict.fromkeys(subject for group, subject in entries if group == category and subject))
        if items:
            lines.extend([f"### {labels[category]}", *[f"- {item}" for item in items], ""])
    if len(lines) == 2:
        lines.extend(["### Изменено", "- Обновление версии приложения.", ""])
    return "\n".join(lines).rstrip() + "\n"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--force", action="store_true")
    parser.add_argument("--output", default=os.environ.get("GITHUB_OUTPUT"))
    args = parser.parse_args()

    commits = commits_since_release()
    current = read_version()
    pending = pending_release(commits)

    if pending:
        version = pending
        changelog = CHANGELOG_FILE.read_text(encoding="utf-8")
        found = re.search(
            rf"(?ms)^##\s+{re.escape(version)}\s*$\n.*?(?=^##\s+|\Z)",
            changelog,
        )
        notes = found.group(0).strip() if found else f"## {version}\n\nРелиз Playlist Player."
        should_release = True
    else:
        classified = [classify(commit) for commit in commits]
        levels = [item[0] for item in classified if item[0]]
        if not levels and not args.force:
            should_release, version, notes = False, version_string(current), ""
        else:
            level = "major" if "major" in levels else "minor" if "minor" in levels else "patch"
            version = version_string(bump_version(current, level))
            entries = [(category, subject) for kind, category, subject in classified if kind]
            notes = changelog_section(version, entries)
            project = PROJECT_FILE.read_text(encoding="utf-8")
            updated, count = VERSION_RE.subn(f'MARKETING_VERSION: "{version}"', project, count=1)
            if count != 1:
                raise SystemExit("Не удалось обновить MARKETING_VERSION в project.yml")
            PROJECT_FILE.write_text(updated, encoding="utf-8")
            old = CHANGELOG_FILE.read_text(encoding="utf-8")
            CHANGELOG_FILE.write_text(prepend_changelog(old, notes), encoding="utf-8")
            should_release = True

    if args.output:
        with open(args.output, "a", encoding="utf-8") as output:
            output.write(f"version={version}\nshould_release={'true' if should_release else 'false'}\n")
            output.write("notes<<RELEASE_NOTES_EOF\n" + notes.rstrip() + "\nRELEASE_NOTES_EOF\n")
    Path("release-notes.md").write_text(notes, encoding="utf-8")
    print(f"Релиз: {'да' if should_release else 'нет'}; версия: {version}")
    if notes:
        print(notes)


if __name__ == "__main__":
    main()
