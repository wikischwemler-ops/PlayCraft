"""Checks an MCP server with the official client: python tools/mcp_check.py server.exe [tool={json} ...]

Prints the answers and fails if a call returns an error.
"""
import asyncio
import json
import os
import sys

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


async def main(command, calls):
    server = StdioServerParameters(command=command, env=dict(os.environ))
    async with stdio_client(server) as (r, w), ClientSession(r, w) as s:
        info = await s.initialize()
        print(info.serverInfo.name, info.serverInfo.version, "protocol", info.protocolVersion)
        print("tools:", ", ".join(t.name for t in (await s.list_tools()).tools))
        for call in calls:
            name, _, args = call.partition("=")
            result = await s.call_tool(name, json.loads(args or "{}"))
            print("==", name)
            for c in result.content:
                print(getattr(c, "text", f"<{c.type}>")[:2000])
            if result.isError:
                sys.exit("the call failed")


asyncio.run(main(sys.argv[1], sys.argv[2:]))
