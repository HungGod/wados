# the browser the checks drive; run once
mkdir -p /tmp/claude-1000/s/261110487722/scratchpad/pics; cd "$(dirname "$0")/.." && podman run -d --rm --name spike-chrome --security-opt label=disable -v "$PWD:/w:ro" localhost/spike-chrome:amd64 /usr/lib64/chromium-browser/headless_shell --no-sandbox --remote-debugging-port=9334 --hide-scrollbars --disable-gpu about:blank
