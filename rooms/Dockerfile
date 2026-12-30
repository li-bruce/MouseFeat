FROM python:3.13-slim
WORKDIR /app
COPY LICENSE THIRD_PARTY_NOTICES.txt ./
COPY rooms/server.py rooms/flock.py ./rooms/
COPY rooms/client/index.html rooms/client/room.css rooms/client/room.js ./rooms/client/
COPY docs/site/ink.wasm ./docs/site/
USER 65534:65534
EXPOSE 8765
CMD ["python", "-B", "rooms/server.py", "--host", "0.0.0.0"]
