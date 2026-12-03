import json
import unittest
from types import SimpleNamespace

from app.chat.engine import ChatEngine


class FakeExternal:
    model = "typhoon-test"

    def __init__(self, replies):
        self.replies, self.sent = list(replies), []

    def chat(self, messages, tools=None, tool_choice="auto", **kw):
        self.sent.append(json.dumps(messages, ensure_ascii=False))
        return self.replies.pop(0)


class FakeTools:
    def __init__(self):
        self.calls = []

    def call(self, name, args):
        self.calls.append((name, dict(args)))
        return json.dumps([{"name": "Gi0/1", "value": 2, "serial": "FOC1", "key_": "k"}])


class ChatEngineTests(unittest.TestCase):
    def engine(self, replies, thread=None):
        e = ChatEngine.__new__(ChatEngine)
        e._external, e._tools = FakeExternal(replies), FakeTools()
        stored = []

        class Sess:
            def __enter__(s): return s
            def __exit__(s, *a): return False
            def begin(s): return s
            def execute(s, q, params=None):
                stored.append(params)
                return []
        import app.chat.engine as mod
        mod.Session = lambda engine: Sess()
        mod._rows = lambda session, sql, **p: ([thread] if thread and "FROM chat_threads" in sql else [])
        e._engine = None
        return e, stored

    def test_question_is_masked_and_tools_fixed_to_alert_host(self):
        e, stored = self.engine([
            {"content": "", "tool_calls": [{"id": "c1", "function": {"name": "get_host_items",
                                                                    "arguments": '{"host": "other"}'}}]},
            {"content": "ลิงก์ล่มเพราะ SFP ที่ 10.9.9.9"}],
            thread={"host": "sw01", "context": "{}", "zabbix_event_id": "1"})
        answer = e.answer("t1", "admin", "ทำไม 10.1.2.3 ล่ม password=abc")
        sent = "".join(e._external.sent)
        for leak in ("10.1.2.3", "abc", "FOC1"):
            self.assertNotIn(leak, sent)
        self.assertEqual(e._tools.calls[0], ("get_host_items", {"host": "sw01"}))
        self.assertNotIn("10.9.9.9", answer)

    def test_general_question_has_no_tools(self):
        e, _ = self.engine([{"content": "OSPF คือ..."}])
        self.assertIn("OSPF", e.answer("chan", "admin", "OSPF คืออะไร"))
        self.assertEqual(e._tools.calls, [])

    def test_event_id_detection(self):
        from app.chat.discord_bot import event_id_from_message
        msg = SimpleNamespace(content="", embeds=[], message_snapshots=[SimpleNamespace(
            content="", embeds=[SimpleNamespace(title="🟡 เกิดปัญหา", description="[ดูใน Zabbix](http://x/tr_events.php?triggerid=9&eventid=1252)")])])
        self.assertEqual(event_id_from_message(msg), "1252")
        self.assertEqual(event_id_from_message(SimpleNamespace(content="ช่วยดู #77 หน่อย", embeds=[])), "77")


if __name__ == "__main__":
    unittest.main()


class SlashCommandTests(unittest.TestCase):
    def test_commands_registered_and_documented(self):
        from app.chat.discord_bot import HELP, NorasChatBot
        bot = NorasChatBot.__new__(NorasChatBot)
        import discord
        from discord import app_commands
        discord.Client.__init__(bot, intents=discord.Intents.none())
        bot.tree = app_commands.CommandTree(bot)
        bot._register_commands()
        names = {c.name for c in bot.tree.get_commands()}
        self.assertEqual(names, {"help", "clear", "ask", "alert", "problems", "status"})
        for name in names:
            self.assertIn(f"/{name}", HELP)


class ClearDeletesTests(unittest.TestCase):
    def msg(self, type_=None, pinned=False, has_thread=False):
        import discord
        return SimpleNamespace(type=type_ or discord.MessageType.default, pinned=pinned,
                               flags=SimpleNamespace(has_thread=has_thread))

    def test_clear_deletes_chat_but_keeps_pins_thread_starters_and_system(self):
        import discord
        from app.chat.discord_bot import deletable
        self.assertTrue(deletable(self.msg()))
        self.assertTrue(deletable(self.msg(discord.MessageType.reply)))
        self.assertTrue(deletable(self.msg(discord.MessageType.chat_input_command)))
        self.assertFalse(deletable(self.msg(pinned=True)))
        self.assertFalse(deletable(self.msg(has_thread=True)))
        self.assertFalse(deletable(self.msg(discord.MessageType.thread_starter_message)))
        self.assertFalse(deletable(self.msg(discord.MessageType.pins_add)))


class NotificationChannelTests(unittest.IsolatedAsyncioTestCase):
    async def test_no_command_runs_in_notification_channel(self):
        import os
        import discord
        from app.chat.discord_bot import GuardedTree, NorasChatBot
        os.environ["DISCORD_CHANNEL_ID"] = "100"
        bot = NorasChatBot.__new__(NorasChatBot)
        discord.Client.__init__(bot, intents=discord.Intents.none())
        bot.chat_channel = SimpleNamespace(id=200, mention="#noras-chat")
        bot.tree = GuardedTree(bot)
        sent = []

        class Resp:
            async def send_message(self, text, ephemeral=False):
                sent.append((text, ephemeral))

        def inter(channel):
            return SimpleNamespace(channel=channel, response=Resp())

        self.assertFalse(await bot.tree.interaction_check(inter(SimpleNamespace(id=100))))
        self.assertIn("แจ้งเตือนเท่านั้น", sent[-1][0])
        self.assertTrue(sent[-1][1])
        self.assertFalse(await bot.tree.interaction_check(inter(SimpleNamespace(id=300))))
        self.assertTrue(await bot.tree.interaction_check(inter(SimpleNamespace(id=200))))
        self.assertEqual(len(sent), 2)
