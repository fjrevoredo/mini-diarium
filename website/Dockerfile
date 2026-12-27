FROM nginx:alpine
COPY . /usr/share/nginx/html
# nginx does not start when the folder of a log file is missing.
RUN mkdir -p /var/log/fenmark
COPY nginx.conf /etc/nginx/conf.d/default.conf
EXPOSE 80
