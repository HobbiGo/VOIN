FROM python:3.11-slim
WORKDIR /code
COPY ./requirements.txt /code/requirements.txt
RUN pip install --no-cache-dir --upgrade -r /code/requirements.txt
COPY . .
EXPOSE 7860
CMD ["sh", "-c", "exec gunicorn node:app --bind 0.0.0.0:${PORT:-7860} --workers 1 --threads 4 --timeout 120"]
