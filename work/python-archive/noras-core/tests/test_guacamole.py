import base64
import unittest

from app.access.guacamole import client_url, connection_params


class GuacamoleTests(unittest.TestCase):
    def test_client_url_is_guacamoles_connection_identifier(self):
        url = client_url(7)
        ident = url.rsplit("/", 1)[1]
        self.assertEqual(base64.b64decode(ident + "=" * (-len(ident) % 4)), b"7\0c\0postgresql")
        self.assertTrue(url.startswith("http://127.0.0.1:8095/guacamole/#/client/"))

    def test_no_secrets_and_no_keystrokes_recorded(self):
        p = connection_params("192.168.100.2", "sw-2960s-01")
        self.assertNotIn("password", p)
        self.assertNotIn("username", p)
        self.assertEqual(p["recording-include-keys"], "false")
        self.assertEqual((p["hostname"], p["port"]), ("192.168.100.2", "22"))
        self.assertIn("sw-2960s-01", p["typescript-name"])

    def test_putty_like_terminal(self):
        p = connection_params("192.168.100.2", "sw")
        self.assertEqual((p["font-name"], p["color-scheme"], p["terminal-type"], p["backspace"]),
                         ("Liberation Mono", "gray-black", "xterm", "127"))


if __name__ == "__main__":
    unittest.main()
