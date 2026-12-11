"""Build admission classifies work, not the existence of the cargo binary."""
import unittest
from evals.paired.build_admission import classify_activity


class BuildAdmissionTests(unittest.TestCase):
    def test_cargo_metadata_is_not_compilation(self):
        self.assertIsNone(classify_activity('cargo', ['metadata', '--format-version', '1']))

    def test_cargo_test_blocks_inference(self):
        self.assertEqual(classify_activity('cargo', ['test', '-p', 'example']), 'cargo:test')

    def test_unknown_cargo_alias_blocks_inference(self):
        self.assertEqual(classify_activity('cargo', ['custom-alias']), 'cargo:other')

    def test_cargo_version_is_not_compilation(self):
        self.assertIsNone(classify_activity('cargo', ['--version']))

    def test_rustc_compilation_blocks_inference(self):
        self.assertEqual(classify_activity('rustc', ['--crate-name', 'example', 'src/lib.rs']), 'rustc')

    def test_rustc_version_is_not_compilation(self):
        self.assertIsNone(classify_activity('rustc', ['-vV']))

    def test_clippy_blocks_inference(self):
        self.assertEqual(classify_activity('clippy-driver', ['--crate-name', 'example']), 'clippy-driver')

    def test_metadata_after_global_flags_remains_a_query(self):
        self.assertIsNone(classify_activity('cargo', ['--color', 'never', 'metadata', '--no-deps']))

    def test_build_after_global_flags_remains_blocking(self):
        self.assertEqual(classify_activity('cargo', ['--color', 'never', 'build']), 'cargo:build')

    def test_incomplete_global_option_blocks_inference(self):
        self.assertEqual(classify_activity('cargo', ['--color']), 'cargo:other')


if __name__ == '__main__':
    unittest.main()
