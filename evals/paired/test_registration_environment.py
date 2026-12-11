"""Public freeze/verify guarantees for the declared memory configuration."""
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from evals.paired.skill_workflow import freeze, verify_plan


class RegistrationEnvironmentTests(unittest.TestCase):
    def test_returned_registration_cannot_change_the_next_capture_environment(self):
        with TemporaryDirectory() as directory:
            first = freeze(Path(directory)/'first',Path(sys.executable),'http://127.0.0.1:9/v1','controlled')
            try:
                first['product_env']['NER_EXTRACTOR'] = 'unregistered'
                second = freeze(Path(directory)/'second',Path(sys.executable),'http://127.0.0.1:9/v1','controlled')
                self.assertEqual(second['product_env']['NER_EXTRACTOR'],'regex')
            finally:
                first['product_env']['NER_EXTRACTOR'] = 'regex'

    def test_declared_environment_must_match_the_actual_capture_configuration(self):
        with TemporaryDirectory() as directory:
            plan = freeze(Path(directory)/'plan',Path(sys.executable),'http://127.0.0.1:9/v1','controlled')
            plan['product_env'] = {**plan['product_env'],'EMBEDDINGS_ENABLED':'true'}
            with self.assertRaisesRegex(ValueError,'environment'):
                verify_plan(plan)


if __name__ == '__main__':
    unittest.main()
