FROM python:3.12-slim
WORKDIR /app
COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt
COPY stormsim/ stormsim/
COPY vehicles/ vehicles/
COPY *.lua params.json tune.py telemetry_server.py ./
ENV MPLBACKEND=Agg
ENTRYPOINT ["python", "-m", "stormsim"]
CMD ["--help"]
