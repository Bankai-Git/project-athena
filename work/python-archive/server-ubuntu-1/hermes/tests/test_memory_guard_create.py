"""memory-guard: skill_manage create shapes Hermes really sent on 2026-11-27 (all blocked).

Run: python3 -m unittest discover -s server-ubuntu-1/hermes/tests
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "hooks"))
import memory_guard as g  # noqa: E402

BODY = "\n\n## CPU\n\nsrc: https://www.cisco.com/x, https://community.cisco.com/y | conf: กลาง | 2026-11-27"
FM = "---\nname: cisco-2960s-cpu\ndescription: CPU issues on 2960S\n---"


def problem(op):
    text = "\n".join(str(op.get(k) or "") for k in ("content", "new_string", "file_content"))
    return g.create_shape_problem(op, text)


class CreateShapeTests(unittest.TestCase):
    def test_category_in_frontmatter_and_no_name(self):          # 01:12-04:19, 25 times
        p = problem({"action": "create",
                     "content": "---\nname: cisco-2960s-cpu\ndescription: d\ncategory: network\n---" + BODY})
        self.assertIn("no 'name' field", p)
        p = problem({"action": "create", "name": "cisco-2960s-cpu",
                     "content": "---\nname: cisco-2960s-cpu\ndescription: d\ncategory: network\n---" + BODY})
        self.assertIn("inside the SKILL.md text", p)
        self.assertIn('"category": "network"', p)

    def test_description_as_a_separate_field(self):              # 04:30-05:10, 5 times
        p = problem({"action": "create", "name": "cisco-isr-2900", "category": "network",
                     "description": "WAN issues", "content": "## WAN" + BODY})
        self.assertIn("not an operation field", p)
        p = problem({"action": "create", "name": "cisco-isr-2900", "category": "network",
                     "content": "## WAN" + BODY})
        self.assertIn("must start with YAML frontmatter", p)

    def test_correct_call_passes(self):                          # 05:13 shape (too late)
        self.assertIsNone(problem({"action": "create", "name": "cisco-2960s-cpu",
                                   "category": "network", "content": FM + BODY}))
        # an extra category line in the frontmatter is harmless when the field is right
        self.assertIsNone(problem({"action": "create", "name": "cisco-2960s-cpu", "category": "network",
                                   "content": FM.replace("---\nname", "---\ncategory: network\nname") + BODY}))

    def test_message_shows_the_right_call(self):
        self.assertIn('"category": "network"', g.CREATE_EXAMPLE)
        self.assertIn("description:", g.CREATE_EXAMPLE)


if __name__ == "__main__":
    unittest.main()
