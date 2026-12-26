import unittest
from unittest.mock import patch

from scripts.release import (
    Commit,
    bump_version,
    changelog_section,
    classify,
    localize_subject,
    prepend_changelog,
    read_version,
    version_string,
)


class ReleaseVersionTests(unittest.TestCase):
    def test_patch_for_fix(self):
        with patch("scripts.release.app_code_changed", return_value=True):
            self.assertEqual(classify(Commit("fix(player): repair queue", ""))[0], "patch")

    def test_feature_is_patch_by_default(self):
        with patch("scripts.release.app_code_changed", return_value=True):
            self.assertEqual(classify(Commit("feat: add equalizer presets", ""))[0], "patch")

    def test_major_for_breaking_change(self):
        with patch("scripts.release.app_code_changed", return_value=True):
            self.assertEqual(classify(Commit("feat!: replace storage format", ""))[0], "major")
            self.assertEqual(classify(Commit("refactor: api", "BREAKING CHANGE: new API"))[0], "major")

    def test_tooling_only_change_does_not_create_app_release(self):
        with patch("scripts.release.app_code_changed", return_value=False):
            self.assertIsNone(classify(Commit("fix(release): improve changelog generation", ""))[0])
            self.assertEqual(classify(Commit("bump:minor", ""))[0], "minor")

    def test_code_change_is_not_suppressed_by_chore_ci_or_docs_subject(self):
        with patch("scripts.release.app_code_changed", return_value=True):
            for subject in (
                "chore: update player implementation",
                "ci: adjust build integration",
                "docs: update app behavior",
            ):
                self.assertEqual(classify(Commit(subject, ""))[0], "patch")

    def test_application_changes_are_not_suppressed_by_release_skip_markers(self):
        with patch("scripts.release.app_code_changed", return_value=True):
            for subject in (
                "perf(ios): optimize spectrum rendering [skip release]",
                "fix(player): repair playback no-release",
            ):
                self.assertEqual(classify(Commit(subject, ""))[0], "patch")

    def test_explicit_bump_levels(self):
        self.assertEqual(classify(Commit("bump:minor", ""))[0], "minor")
        self.assertEqual(classify(Commit("feat: add major player feature", "bump:minor"))[0], "minor")
        self.assertEqual(classify(Commit("bump:major", ""))[0], "major")
        self.assertEqual(classify(Commit("bump", ""))[0], "patch")

    def test_non_release_commit(self):
        with patch("scripts.release.app_code_changed", return_value=False):
            self.assertIsNone(classify(Commit("docs: update README", ""))[0])
            self.assertIsNone(classify(Commit("ci(release): automate publishing", ""))[0])

    def test_english_commit_subject_is_localized(self):
        with patch("scripts.release.app_code_changed", return_value=True):
            result = classify(Commit(
                "fix(settings): clear installer error when installation method changes", ""
            ))
        self.assertEqual(result[1], "Fixed")
        self.assertEqual(
            result[2],
            "Сообщение об ошибке установщика скрывается при смене способа установки.",
        )

    def test_unknown_english_subject_is_omitted_instead_of_fabricated(self):
        self.assertEqual(localize_subject("fix(player): repair unknown subsystem", "fix", "Fixed"), "")
        self.assertEqual(
            localize_subject("Исправлена работа очереди", "fix", "Fixed"),
            "Исправлена работа очереди",
        )

    def test_known_changes_receive_specific_russian_release_notes(self):
        self.assertIn(
            "аудиоспектра",
            localize_subject("perf(ios): analyze streamed audio spectrum in smaller frames", "perf").lower(),
        )
        self.assertIn(
            "профилей vk удалён",
            localize_subject("Compact iOS library filters and remove VK profile import", "", "Changed").lower(),
        )
        self.assertIn(
            "спектр анализируется реже",
            localize_subject("perf(ios): throttle spectrum processing and pause idle audio analysis", "perf").lower(),
        )
        self.assertIn(
            "изолировано от основного интерфейса",
            localize_subject("perf(ios): isolate playback clock updates from player views", "perf").lower(),
        )
        self.assertIn(
            "уменьшаются до фактического размера",
            localize_subject("perf(ios): downsample and cache remote track artwork", "perf").lower(),
        )
        self.assertIn(
            "120 fps",
            localize_subject("Add selectable 120 Hz spectrum rendering and restore iOS CI releases", "").lower(),
        )
        self.assertIn(
            "пакетные команды",
            localize_subject("Batch equalizer spectrum drawing for 120 Hz rendering", "").lower(),
        )
        self.assertIn(
            "размытые подложки",
            localize_subject("Downsample blur compositing for large artwork backdrops [skip release]", "").lower(),
        )

    def test_changelog_deduplicates_repeated_entries(self):
        notes = changelog_section("1.5.6", [
            ("Fixed", "Исправлена обработка очереди."),
            ("Fixed", "Исправлена обработка очереди."),
            ("Fixed", "Исправлена обработка обложек."),
        ])
        self.assertEqual(notes.count("- Исправлена обработка очереди."), 1)
        self.assertEqual(notes.count("- Исправлена обработка обложек."), 1)

    def test_changelog_section_uses_russian_labels_and_fallbacks(self):
        notes = changelog_section("1.5.6", [("Changed", "Обновлена работа приложения.")])
        self.assertIn("### Изменено", notes)
        self.assertNotIn("### Changed", notes)
        self.assertNotIn("Updated", notes)

    def test_russian_changelog_heading_accepts_release_notes(self):
        original = "\n".join(["# Журнал изменений", "", "## 1.5.4", "", "Старые заметки", ""])
        notes = "\n".join(["## 1.5.5", "", "### Добавлено", "- Новая функция.", ""])
        result = prepend_changelog(original, notes)
        self.assertTrue(result.startswith("\n".join(["# Журнал изменений", "", "## 1.5.5"])))
        self.assertNotIn("# Журнал изменений\n\n\n", result)
        self.assertIn("\n".join(["## 1.5.4", "", "Старые заметки"]), result)

    def test_english_changelog_heading_remains_supported(self):
        original = "\n".join(["# Changelog", "", "## 1.5.4", "", "Old notes", ""])
        notes = "\n".join(["## 1.5.5", "", "### Added", "- New feature.", ""])
        result = prepend_changelog(original, notes)
        self.assertTrue(result.startswith("\n".join(["# Changelog", "", "## 1.5.5"])))
        self.assertNotIn("# Changelog\n\n\n", result)
        self.assertIn("\n".join(["## 1.5.4", "", "Old notes"]), result)

    def test_changelog_without_supported_heading_fails_clearly(self):
        with self.assertRaises(SystemExit):
            prepend_changelog("## 1.5.4\n", "## 1.5.5\n")

    def test_version_uses_latest_published_tag_when_project_file_is_stale(self):
        with patch("scripts.release.PROJECT_FILE") as project_file, patch(
            "scripts.release.git", return_value="v1.5.5\nv1.4.9\nnot-a-version"
        ):
            project_file.read_text.return_value = 'MARKETING_VERSION: "1.5.4"'
            self.assertEqual(read_version(), (1, 5, 5))

    def test_version_arithmetic(self):
        self.assertEqual(version_string(bump_version((1, 2, 4), "patch")), "1.2.5")
        self.assertEqual(version_string(bump_version((1, 2, 4), "minor")), "1.3.0")
        self.assertEqual(version_string(bump_version((1, 2, 4), "major")), "2.0.0")


if __name__ == "__main__":
    unittest.main()
