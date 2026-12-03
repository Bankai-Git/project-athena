"""N.O.R.A.S. AI chat bot on Discord (user decision 2026-11-25).

It runs as its own container (service `discord-bot`) with the Core image, and keeps one
outbound WebSocket to the Discord gateway. Nothing listens for inbound traffic.

How a conversation about an alert starts, so the context follows the alert:
  1. The "💬 คุยกับ AI" button on an alert in the alert channel. Zabbix adds the button with
     custom_id "noras_chat:<eventid>".
  2. Forwarding an alert message into the chat channel.
  3. Writing "#<eventid>" (for example #1252) in the chat channel.
Each of these opens a thread in the chat channel. The thread starts with a copy of the
alert and a first AI summary, and everything said in the thread keeps that alert's context.
A question written straight in the chat channel, outside any thread, gets a general answer
without alert data.

Slash commands (user request 2026-11-25), registered for the N.O.R.A.S. server only and
answered only in the chat channel and its threads. Every command is refused everywhere
else, and above all in the notification channel (DISCORD_CHANNEL_ID), which is for Zabbix
alerts only (user request 2026-11-25). One check in the command tree covers every command,
so a new command cannot forget it. The "💬 คุยกับ AI" button on an alert is not a command
and still works there.
  /help      what the bot can do
  /clear     the AI forgets this thread's (or the channel's) conversation and the bot
             deletes the conversation's messages in Discord (user request 2026-11-25).
             Kept: pinned messages and, in the channel, the messages that start an alert
             thread, so the threads stay reachable. The masked audit rows stay in the
             database. Needs the bot permission Manage Messages in the chat channel.
  /ask       ask the AI a question
  /alert     open a chat thread for a Zabbix problem id
  /problems  the open problems right now
  /status    alerts, analyses, Hermes and external AI at a glance

Who can talk to the AI is decided by Discord itself: anyone who can post in the chat
channel. Keep that channel private to the team.
"""

import asyncio
import logging
import os
import re

import discord
from discord import app_commands

from app.chat.engine import ChatEngine
from app.database.engine import create_database_engine
from app.integrations.discord import build_messages, escape_markdown
from app.integrations.external_ai import ExternalAIClient, ExternalAIError
from app.integrations.hermes_tools import HermesToolsClient

logger = logging.getLogger("noras.chat")
EVENT_REF = re.compile(r"#(\d{1,20})\b")
EVENT_IN_LINK = re.compile(r"eventid=(\d{1,20})")
CHAT_NAME = os.getenv("DISCORD_CHAT_CHANNEL_NAME", "noras-chat")
FIRST_QUESTION = "สรุปปัญหานี้ให้หน่อย: เกิดอะไรขึ้น สาเหตุที่เป็นไปได้ และควรตรวจหรือแก้อะไรก่อน"


def event_id_from_message(message: discord.Message) -> str | None:
    """An alert's Zabbix event id, from a forwarded or linked alert, or '#1234'."""
    texts = [message.content or ""]
    for snap in getattr(message, "message_snapshots", None) or []:
        texts.append(getattr(snap, "content", "") or "")
        for embed in getattr(snap, "embeds", []) or []:
            texts += [embed.title or "", embed.description or ""]
    for embed in message.embeds:
        texts += [embed.title or "", embed.description or ""]
    blob = "\n".join(texts)
    match = EVENT_IN_LINK.search(blob) or re.search(r"รหัสปัญหา:\s*(\d{1,20})", blob) or EVENT_REF.search(blob)
    return match.group(1) if match else None


SEV_TH = ["ระบุไม่ได้", "การแจ้งเตือนข้อมูล", "คำเตือน", "ปานกลาง", "สูง", "ร้ายแรงมาก"]
SEV_EMO = ["🚨", "🔵", "🟤", "🟡", "🟠", "🔴"]
HELP = (
    "**N.O.R.A.S. AI: คำสั่งที่ใช้ได้**\n"
    "`/ask คำถาม`: ถาม AI (ใน thread ของ alert จะตอบตามบริบทของ alert นั้น)\n"
    "`/alert รหัสปัญหา`: เปิด thread คุยเรื่องปัญหานั้น (เหมือนกดปุ่ม 💬 คุยกับ AI)\n"
    "`/problems`: ปัญหาที่ยังค้างอยู่ตอนนี้\n"
    "`/status`: สถานะระบบ (alert, การวิเคราะห์, Hermes, AI ภายนอก)\n"
    "`/clear`: ล้างประวัติการคุยของ thread/ห้องนี้ ลบข้อความใน Discord และ AI จะลืมสิ่งที่คุยไว้\n"
    "`/help`: แสดงคำสั่งทั้งหมด\n"
    "นอกจากนี้: กดปุ่ม **💬 คุยกับ AI** ที่ alert, Forward alert มาที่ห้องนี้ หรือพิมพ์ `#รหัสปัญหา`"
)


DELETABLE_TYPES = {discord.MessageType.default, discord.MessageType.reply,
                   discord.MessageType.chat_input_command, discord.MessageType.context_menu_command,
                   discord.MessageType.thread_created}


def deletable(message: discord.Message) -> bool:
    """/clear deletes a message unless it is pinned, starts a thread, or is a system message."""
    return (message.type in DELETABLE_TYPES and not message.pinned
            and not message.flags.has_thread)


class GuardedTree(app_commands.CommandTree):
    """Runs the bot's channel check before every slash command."""

    async def interaction_check(self, interaction: discord.Interaction) -> bool:
        return await self.client._guard(interaction)


class NorasChatBot(discord.Client):
    def __init__(self, chat: ChatEngine) -> None:
        intents = discord.Intents.default()
        intents.message_content = True
        super().__init__(intents=intents, allowed_mentions=discord.AllowedMentions.none())
        self.chat = chat
        self.chat_channel: discord.TextChannel | None = None
        self.tree = GuardedTree(self)
        self._register_commands()

    async def setup_hook(self) -> None:
        guild_id = os.getenv("DISCORD_GUILD_ID", "").strip()
        if guild_id.isdigit():
            guild = discord.Object(id=int(guild_id))
            self.tree.copy_global_to(guild=guild)
            synced = await self.tree.sync(guild=guild)
            logger.info("Slash commands synced to the server: %s", ", ".join(c.name for c in synced))

    def _in_chat(self, channel) -> bool:
        if self.chat_channel is None or channel is None:
            return False
        return channel.id == self.chat_channel.id or (
            isinstance(channel, discord.Thread) and channel.parent_id == self.chat_channel.id)

    def _in_notification(self, channel) -> bool:
        notify = os.getenv("DISCORD_CHANNEL_ID", "").strip()
        if not notify or channel is None:
            return False
        return str(channel.id) == notify or (
            isinstance(channel, discord.Thread) and str(channel.parent_id) == notify)

    async def _guard(self, interaction: discord.Interaction) -> bool:
        if self._in_chat(interaction.channel) and not self._in_notification(interaction.channel):
            return True
        where = self.chat_channel.mention if self.chat_channel else "#noras-chat"
        if self._in_notification(interaction.channel):
            text = f"🚫 ห้องนี้ใช้สำหรับแจ้งเตือนเท่านั้น ไม่รับคำสั่งใด ๆ ใช้คำสั่งได้ที่ {where}"
        else:
            text = f"ใช้คำสั่งนี้ได้ในห้อง {where} และ thread ของห้องนั้น"
        await interaction.response.send_message(text, ephemeral=True)
        return False

    def _register_commands(self) -> None:
        tree = self.tree

        @tree.command(name="help", description="คำสั่งทั้งหมดของ N.O.R.A.S. AI")
        async def help_cmd(interaction: discord.Interaction) -> None:
            await interaction.response.send_message(HELP, ephemeral=True)

        @tree.command(name="clear", description="ล้างประวัติการคุยของ thread/ห้องนี้ และลบข้อความใน Discord")
        async def clear_cmd(interaction: discord.Interaction) -> None:
            # Ephemeral, so the reply is not itself part of the history being deleted.
            await interaction.response.defer(ephemeral=True, thinking=True)
            channel = interaction.channel
            n = await asyncio.to_thread(self.chat.clear, str(channel.id), str(interaction.user))
            try:
                removed = await channel.purge(limit=None, check=deletable,
                                              reason=f"/clear by {interaction.user}")
                discord_line = f"ลบข้อความในห้องนี้แล้ว {len(removed)} ข้อความ"
            except discord.Forbidden:
                logger.warning("/clear: missing Manage Messages in %s", channel)
                discord_line = "⚠️ ลบข้อความใน Discord ไม่ได้: บอทยังไม่มีสิทธิ์ Manage Messages ในห้องนี้"
            except discord.HTTPException as exc:
                logger.warning("/clear: delete failed in %s: %s", channel, exc)
                discord_line = "⚠️ ลบข้อความใน Discord ได้ไม่ครบ ลองสั่ง /clear อีกครั้ง"
            await interaction.followup.send(
                f"🧹 ล้างประวัติการคุยแล้ว (AI จะไม่นำ {n} ข้อความก่อนหน้ามาใช้อีก)\n{discord_line}\n"
                "บริบทของ alert ยังอยู่ และบันทึกเดิมยังเก็บไว้ใน N.O.R.A.S. เพื่อการตรวจสอบย้อนหลัง",
                ephemeral=True)

        @tree.command(name="ask", description="ถาม AI (ใน thread ของ alert จะตอบตามบริบทของ alert นั้น)")
        @app_commands.describe(question="คำถาม")
        async def ask_cmd(interaction: discord.Interaction, question: str) -> None:
            await interaction.response.defer(thinking=True)
            try:
                answer = await asyncio.to_thread(self.chat.answer, str(interaction.channel.id),
                                                 str(interaction.user), question)
            except ExternalAIError:
                answer = "⚠️ ตอนนี้ AI ภายนอกยังตอบไม่ได้ ลองใหม่อีกครั้งในอีกสักครู่"
            first = True
            for payload in build_messages(f"🤖 {escape_markdown(question)[:200]}\n{answer}"):
                embeds = [discord.Embed.from_dict(e) for e in payload["embeds"]]
                if first:
                    await interaction.followup.send(embeds=embeds)
                    first = False
                else:
                    await interaction.channel.send(embeds=embeds)

        @tree.command(name="alert", description="เปิด thread คุยเรื่องปัญหานี้กับ AI")
        @app_commands.describe(event_id="รหัสปัญหา (Zabbix event ID) เช่น 1252")
        async def alert_cmd(interaction: discord.Interaction, event_id: str) -> None:
            event_id = event_id.strip().lstrip("#")
            if not event_id.isdigit():
                await interaction.response.send_message("รหัสปัญหาต้องเป็นตัวเลข เช่น 1252", ephemeral=True)
                return
            await interaction.response.defer(ephemeral=True, thinking=True)
            thread = await self.open_alert_thread(event_id, str(interaction.user))
            await interaction.followup.send(f"เปิดห้องคุยเรื่องปัญหา #{event_id} แล้ว → {thread.mention}"
                                            if thread else f"ไม่พบปัญหา #{event_id} ใน N.O.R.A.S. Core",
                                            ephemeral=True)

        @tree.command(name="problems", description="ปัญหาที่ยังค้างอยู่ตอนนี้")
        async def problems_cmd(interaction: discord.Interaction) -> None:
            rows = await asyncio.to_thread(self.chat.open_problems, 15)
            if not rows:
                await interaction.response.send_message("✅ ตอนนี้ไม่มีปัญหาค้างอยู่")
                return
            lines = [f"{SEV_EMO[int(r['severity'])]} `#{r['eventid']}` {escape_markdown(r['technical_name'])}: "
                     f"{escape_markdown(r['name'])[:90]}" for r in rows]
            await interaction.response.send_message(embed=discord.Embed(
                title=f"⏳ ปัญหาที่ยังค้างอยู่ ({len(rows)})",
                description="\n".join(lines) + "\n\nใช้ `/alert รหัสปัญหา` เพื่อคุยกับ AI เรื่องนั้น",
                color=0xFB8C00))

        @tree.command(name="status", description="สถานะระบบ N.O.R.A.S. โดยย่อ")
        async def status_cmd(interaction: discord.Interaction) -> None:
            await interaction.response.defer(thinking=True)
            st = await asyncio.to_thread(self.chat.status)
            probs = st["problems"]
            prob_line = (", ".join(f"{SEV_EMO[s]} {SEV_TH[s]} {n}" for s, n in sorted(probs.items(), reverse=True))
                         if probs else "✅ ไม่มี")
            a = st["analyses"] or {}
            hermes = {2: "✅ ปกติ", 1: "⚠️ มีปัญหา", 0: "❌ ติดต่อไม่ได้"}.get(
                int(float(st["hermes"])) if st["hermes"] is not None else -1, "❔ ไม่ทราบ")
            text = (f"ปัญหาค้าง: {prob_line}\n"
                    f"AI วิเคราะห์ 24 ชม.: สำเร็จ {a.get('done', 0)} · รอคิว {a.get('queued', 0)} · ล้มเหลว {a.get('failed', 0)}\n"
                    f"Hermes: {hermes}\n"
                    f"AI ภายนอก (Typhoon): {'✅ ตอบได้' if st['external'] else '❌ ติดต่อไม่ได้'}")
            await interaction.followup.send(embed=discord.Embed(title="💚 สถานะ N.O.R.A.S.",
                                                                description=text, color=0x43A047))

    async def on_ready(self) -> None:
        wanted = os.getenv("DISCORD_CHAT_CHANNEL_ID", "").strip()
        for guild in self.guilds:
            for channel in guild.text_channels:
                if (wanted and str(channel.id) == wanted) or (not wanted and channel.name == CHAT_NAME):
                    self.chat_channel = channel
        logger.info("Connected as %s; chat channel: %s", self.user,
                    self.chat_channel.name if self.chat_channel else "NOT FOUND")

    async def _send(self, target: discord.abc.Messageable, text: str) -> None:
        for payload in build_messages(text):
            embeds = [discord.Embed.from_dict(e) for e in payload["embeds"]]
            await target.send(embeds=embeds)

    async def open_alert_thread(self, event_id: str, author: str) -> discord.Thread | None:
        if self.chat_channel is None:
            return None
        payload = await asyncio.to_thread(self.chat.alert, event_id)
        if payload is None:
            return None
        title, body = self.chat.alert_card(payload)
        starter = await self.chat_channel.send(embed=discord.Embed(
            title=escape_markdown(title)[:256], description=escape_markdown(body), color=0x5865F2))
        name = f"#{event_id} {payload.get('name', 'alert')}"[:95]
        thread = await starter.create_thread(name=name, auto_archive_duration=1440)
        await asyncio.to_thread(self.chat.open_thread, str(thread.id), event_id, author)
        async with thread.typing():
            await self._reply(thread, author, FIRST_QUESTION)
        return thread

    async def _reply(self, target: discord.abc.Messageable, author: str, question: str) -> None:
        try:
            answer = await asyncio.to_thread(self.chat.answer, str(target.id), author, question)
        except ExternalAIError as exc:
            logger.warning("chat: external AI failed: %s", exc)
            answer = "⚠️ ตอนนี้ AI ภายนอกยังตอบไม่ได้ ลองใหม่อีกครั้งในอีกสักครู่"
        await self._send(target, f"🤖 N.O.R.A.S. AI\n{answer}")

    async def on_interaction(self, interaction: discord.Interaction) -> None:
        custom_id = (interaction.data or {}).get("custom_id", "")
        if custom_id.startswith("noras_makeup:"):
            # "Make up the lost learning?" (sessions.py): the administrator decides.
            from app.analysis.sessions import decide_offer
            _, offer_id, hours = custom_id.split(":", 2)
            answer = await asyncio.to_thread(decide_offer, self.chat._engine, offer_id, int(hours),
                                             str(interaction.user))
            await interaction.response.send_message(answer)
            return
        if not custom_id.startswith("noras_chat:"):
            return
        event_id = custom_id.split(":", 1)[1]
        await interaction.response.defer(ephemeral=True, thinking=True)
        thread = await self.open_alert_thread(event_id, str(interaction.user))
        await interaction.followup.send(
            f"เปิดห้องคุยเรื่องปัญหา #{event_id} แล้ว → {thread.mention}" if thread
            else "ไม่พบข้อมูล alert นี้ใน N.O.R.A.S. Core หรือยังไม่ได้ตั้งห้อง noras-chat", ephemeral=True)

    async def on_message(self, message: discord.Message) -> None:
        if message.author.bot or self.chat_channel is None:
            return
        channel = message.channel
        author = str(message.author)
        # A thread under the chat channel: continue that conversation.
        if isinstance(channel, discord.Thread) and channel.parent_id == self.chat_channel.id:
            if await asyncio.to_thread(self.chat.is_thread, str(channel.id)):
                async with channel.typing():
                    await self._reply(channel, author, message.content)
            return
        if channel.id != self.chat_channel.id:
            return
        # In the chat channel itself: an alert reference opens a thread, else a general answer.
        event_id = event_id_from_message(message)
        if event_id:
            thread = await self.open_alert_thread(event_id, author)
            if thread is None:
                await message.reply(f"ไม่พบปัญหา #{event_id} ใน N.O.R.A.S. Core", mention_author=False)
            return
        if message.content.strip():
            async with channel.typing():
                await self._reply(channel, author, message.content)


def main() -> None:
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(name)s: %(message)s")
    external = ExternalAIClient(os.environ["EXTERNAL_AI_BASE_URL"], os.environ["EXTERNAL_AI_API_KEY"],
                                os.environ["EXTERNAL_AI_MODEL"], timeout=90)
    tools = HermesToolsClient(os.getenv("HERMES_TOOLS_URL", "http://hermes-tools:8650"),
                              os.getenv("HERMES_TOOLS_TOKEN", ""))
    chat = ChatEngine(create_database_engine(os.environ["DATABASE_URL"]), external, tools)
    NorasChatBot(chat).run(os.environ["DISCORD_BOT_TOKEN"], log_handler=None)


if __name__ == "__main__":
    main()
