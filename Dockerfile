FROM python:3.13-slim

ENV PYTHONDONTWRITEBYTECODE=1 \
    PYTHONUNBUFFERED=1

WORKDIR /code

COPY requirements.txt /code/requirements.txt
RUN pip install --no-cache-dir --upgrade pip \
    && pip install --no-cache-dir -r /code/requirements.txt

COPY . /code

EXPOSE 5000

CMD ["gunicorn", "node:app", "--bind", "0.0.0.0:5000", "--workers", "2", "--threads", "4", "--timeout", "30"]
